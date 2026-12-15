import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import vm from "node:vm";

const page = readFileSync(new URL("../assets/moderation-extension/moderation/page.js", import.meta.url), "utf8");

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
    sent, window,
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
    op: "feed", ready: true, streamerzModeration: "page", channel: "fixture",
  }, { op: "raid", id: "raid-message", source: "42", streamerzModeration: "page", channel: "fixture" }]);
  tab.send("stop");
  notify("raider", "42");
  assert.equal(tab.sent.length, 2);
});

test("Twitch attaches to late and replaced feeds and leaves the page's value alone on disconnect", () => {
  const tab = browser("www.twitch.tv");
  const first = new EventTarget(), second = new EventTarget();
  const notify = (feed, id) => feed.dispatchEvent(new CustomEvent("notification", { detail: JSON.stringify({
    type: "chat-highlight", data: { msg_id: id, highlights: [{type: "raider", source_channel_id: "42"}] },
  }) }));
  tab.send("start");
  assert.equal(tab.sent.at(-1).ready, false);
  tab.window.__twitch_pubsub_events = first;
  assert.equal(tab.sent.at(-1).ready, true);
  notify(first, "first");
  tab.window.__twitch_pubsub_events = second;
  notify(first, "stale");
  notify(second, "second");
  tab.send("stop");
  notify(second, "disconnected");
  assert.equal(tab.window.__twitch_pubsub_events, second);
  assert.deepEqual(tab.sent.filter(item => item.op === "raid").map(item => item.id), ["first", "second"]);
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
  const list = { isConnected: true, querySelectorAll: selector => selector.includes("auto-mod") ? items : visible };
  const tab = browser("www.youtube.com", {
    document: { querySelector: () => list },
    MutationObserver: class {
      constructor(callback) { this.callback = callback; }
      observe(target) { if (target === list) changed = this.callback; }
      disconnect() {}
    },
  });
  tab.send("start");
  assert.equal(tab.sent[1].text, "Test");
  tab.send("approve", { id: "held" }, "https://example.org");
  tab.send("approve", { id: "other" });
  assert.equal(clicks, 0);
  assert.equal(tab.sent.at(-1).op, "reviewFailed");
  tab.send("approve", { id: "held" });
  assert.equal(clicks, 1);
  assert.equal(tab.sent.at(-2).op, "removed");
  assert.equal(tab.sent.at(-1).op, "approved");
  assert.equal(tab.sent.at(-1).id, "held");
});

test("YouTube detects holds with unknown button labels and rebinds to a replaced chat list", () => {
  let list = null;
  const listeners = new Map();
  const document = { querySelector: () => list };
  const createList = (id, label) => ({ isConnected: true, querySelectorAll: () => [{
    data: {id, authorName: {simpleText: "Ana"}, message: {simpleText: "Test"}},
    querySelectorAll: () => [{textContent: label, getAttribute: () => null}],
  }] });
  const tab = browser("www.youtube.com", { document, MutationObserver: class {
    constructor(callback) { this.callback = callback; }
    observe(target) { this.target = target; listeners.set(target, this.callback); }
    disconnect() { listeners.delete(this.target); }
  } });
  tab.send("start");
  assert.equal(tab.sent.at(-1).ready, false);
  list = createList("first", "Afficher");
  listeners.get(document)();
  assert.equal(tab.sent.at(-1).op, "held");
  assert.equal(tab.sent.at(-1).canApprove, false);
  list.isConnected = false;
  list = createList("second", "Mostrar");
  listeners.get(document)();
  assert.equal(tab.sent.at(-2).op, "removed");
  assert.equal(tab.sent.at(-1).id, "second");
  assert.equal(tab.sent.at(-1).canApprove, true);
});

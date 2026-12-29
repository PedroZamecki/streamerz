// Run with node --test dev/overlays-client.test.mjs. No browser or running app needed.
import { test } from "node:test";
import assert from "node:assert/strict";
import vm from "node:vm";
import { readFileSync } from "node:fs";

const CLIENT_SRC = readFileSync(new URL("../assets/overlays/client.js", import.meta.url), "utf8");

function makeElement(tag) {
  const classes = new Set();
  const styles = Object.create(null);
  const el = {
    tagName: tag.toUpperCase(),
    className: "",
    textContent: "",
    dataset: {},
    children: [],
    hidden: false,
    isConnected: true,
    _srcSet: 0,
    style: {
      setProperty(k, v) { styles[k] = v; },
      getPropertyValue(k) { return styles[k] || ""; },
      _styles: styles,
    },
    classList: {
      add(...cs) { cs.forEach(c => classes.add(c)); },
      remove(...cs) { cs.forEach(c => classes.delete(c)); },
      contains(c) { return classes.has(c); },
    },
    append(...nodes) {
      for (const n of nodes) {
        if (n && n._fragment) this.children.push(...n.children);
        else this.children.push(n);
      }
    },
    _animations: [],
    animate(frames, opts) {
      let resolveFinished;
      const finished = new Promise(r => { resolveFinished = r; });
      const anim = {
        frames,
        opts,
        cancelled: false,
        finished,
        finish() { resolveFinished(); },
        cancel() { this.cancelled = true; resolveFinished(); },
      };
      this._animations.push(anim);
      return anim;
    },
  };
  let srcVal;
  Object.defineProperty(el, "src", {
    get() { return srcVal; },
    set(v) { el._srcSet++; srcVal = v; },
    enumerable: true,
  });
  return el;
}

function loadClient({
  config = { server: "http://127.0.0.1:7474", settings: {}, controls: {}, group: "Demo", token: "tok" },
  search = "",
  pathname = "/overlays/Demo/index.html",
  fetchHandler = async () => ({ json: async () => ({ ok: true }) }),
} = {}) {
  const state = {
    sockets: [],
    timers: new Map(),
    calls: [],
    listeners: new Map(),
    audios: [],
    reloaded: 0,
    head: makeElement("head"),
    errors: [],
  };
  let nextTimer = 0;

  class MockWebSocket {
    constructor(url) {
      this.url = url;
      this.closed = false;
      state.sockets.push(this);
    }
    close() { this.closed = true; }
  }

  class MockAudio {
    constructor(url) {
      this.url = url;
      this.volume = 1;
      this.paused = false;
      this.played = false;
      state.audios.push(this);
    }
    play() { this.played = true; return Promise.resolve(); }
    pause() { this.paused = true; }
  }

  const document = {
    readyState: "complete",
    head: state.head,
    documentElement: state.head,
    currentScript: { textContent: "\n\n\n" },
    createElement: tag => makeElement(tag),
    createDocumentFragment: () => ({ _fragment: true, children: [], append(...nodes) { this.children.push(...nodes); } }),
  };

  const window = {};
  const location = {
    origin: "http://127.0.0.1:7474",
    href: "http://127.0.0.1:7474" + pathname + search,
    pathname,
    search,
    reload() { state.reloaded++; },
  };

  const ctx = vm.createContext({
    window,
    location,
    document,
    URLSearchParams,
    WebSocket: MockWebSocket,
    Audio: MockAudio,
    fetch: async (url, init) => {
      const body = init?.body ? JSON.parse(init.body) : null;
      state.calls.push({ url, body });
      return fetchHandler(body, url);
    },
    setTimeout(fn, ms) {
      const id = ++nextTimer;
      state.timers.set(id, { fn, ms });
      return id;
    },
    clearTimeout(id) { state.timers.delete(id); },
    addEventListener(type, fn) { (state.listeners.get(type) || state.listeners.set(type, []).get(type)).push(fn); },
    console: { error(...a) { state.errors.push(a); } },
  });

  const code = CLIENT_SRC.replace("__STREAMERZ__", JSON.stringify(config));
  vm.runInContext(code, ctx);

  function flushNextTimer() {
    const first = state.timers.entries().next();
    if (first.done) return null;
    const [id, entry] = first.value;
    state.timers.delete(id);
    entry.fn();
    return entry.ms;
  }

  return { streamerz: window.streamerz, window, state, flushNextTimer };
}

test("websocket reconnect backs off exponentially and resets on open", () => {
  const { streamerz, state, flushNextTimer } = loadClient();
  streamerz.on("viewers", () => {});
  assert.equal(flushNextTimer(), 0);
  assert.equal(state.sockets.length, 1);

  const delays = [];
  for (let i = 0; i < 6; i++) {
    state.sockets.at(-1).onclose();
    delays.push(flushNextTimer());
  }
  assert.deepEqual(delays, [2000, 4000, 8000, 16000, 30000, 30000]);

  // A successful connection resets backoff to 2000ms.
  state.sockets.at(-1).onopen();
  state.sockets.at(-1).onclose();
  assert.equal(flushNextTimer(), 2000);
});

test("a page Streamerz served says when, so a file saved while it was away loads it again", () => {
  const { streamerz, state, flushNextTimer } = loadClient({
    config: { server: "http://127.0.0.1:7474", settings: {}, controls: {}, group: "Demo", token: "tok", served: 1700000000000 },
  });
  streamerz.on("score", () => {});
  flushNextTimer();
  assert.equal(new URL(state.sockets[0].url).searchParams.get("served"), "1700000000000");

  // A copy saved to disk has no stamp, and asks for nothing.
  const copy = loadClient();
  copy.streamerz.on("score", () => {});
  copy.flushNextTimer();
  assert.equal(new URL(copy.state.sockets[0].url).searchParams.get("served"), null);
});

test("stale websocket messages and malformed JSON are ignored", () => {
  const { streamerz, state, flushNextTimer } = loadClient();
  const seen = [];
  streamerz.on("score", v => seen.push(v));
  flushNextTimer();
  const first = state.sockets[0];

  // Trigger a reconnect by adding another listener.
  streamerz.on("ad", () => {});
  flushNextTimer();
  const second = state.sockets[1];
  assert.equal(first.closed, true);

  // Stale socket message must be ignored.
  first.onmessage?.({ data: JSON.stringify({ event: { source: "Overlay", type: "score" }, data: "stale" }) });
  assert.deepEqual(seen, []);

  // Malformed JSON and missing event object must not throw.
  second.onmessage({ data: "{not json" });
  second.onmessage({ data: "null" });
  second.onmessage({ data: "{}" });
  second.onmessage({ data: JSON.stringify({ event: { source: "Overlay", type: "score" }, data: "live" }) });
  assert.deepEqual(seen, ["live"]);
});

// A page that asked for history, with the answer held until the test gives it.
function withHistory() {
  let answer, fail;
  const client = loadClient({
    fetchHandler: () => new Promise((resolve, reject) => {
      answer = lines => resolve({ json: async () => ({ ok: true, lines }) });
      fail = reject;
    }),
  });
  const live = (type, data, source = "Chat") =>
    client.state.sockets.at(-1).onmessage({ data: JSON.stringify({ event: { source, type }, data }) });
  const settle = () => new Promise(r => setImmediate(r));
  return { ...client, live, settle, answer: lines => (answer(lines), settle()), fail: e => (fail(e), settle()) };
}

const msg = (msgId, platform = "twitch") => ({ platform, msgId, user: "ana", text: "text " + msgId });

test("chat history comes first, and a line that also arrived live is given once", async () => {
  const c = withHistory();
  const seen = [];
  c.streamerz.chat(l => seen.push(l.platform + " " + l.msgId), { history: 10, removed: r => seen.push("removed " + r.msgId) });
  c.flushNextTimer();
  c.live("Line", msg("2"));
  c.live("Removed", { platform: "twitch", msgId: "2" });
  c.live("Line", msg("4"));
  assert.deepEqual(seen, [], "live lines wait for the history");
  await c.answer([msg("1"), msg("2"), msg("3")]);
  // The removal of a line is told after the line itself.
  assert.deepEqual(seen, ["twitch 1", "twitch 2", "twitch 3", "removed 2", "twitch 4"]);

  // A live copy still on its way when the history came; the same id elsewhere is another message.
  seen.length = 0;
  c.live("Line", msg("3"));
  c.live("Line", msg("3", "kick"));
  c.live("Line", msg("5"));
  assert.deepEqual(seen, ["kick 3", "twitch 5"]);
});

test("alerts history is not doubled by a live copy, which has no msgId", async () => {
  const c = withHistory();
  const seen = [];
  c.streamerz.alerts(a => seen.push(a.user + (a.kind ? " live" : "")), { history: 10 });
  c.flushNextTimer();
  const event = user => ({ platform: "twitch", user, userId: user, event: "subscribed", time: "12:00", text: "" });
  const alert = user => ({ ...event(user), kind: "sub", args: {} });
  c.live("Alert", alert("bo"));
  c.live("Alert", alert("cy"));
  await c.answer([event("ana"), event("bo")]);
  assert.deepEqual(seen, ["ana", "bo", "cy live"]);

  // Without an id only what waited is matched: the same thing happening again later is new.
  seen.length = 0;
  c.live("Alert", alert("ana"));
  assert.deepEqual(seen, ["ana live"]);
});

test("a history that fails lets the held lines through, and Test is never held", async () => {
  const c = withHistory();
  const seen = [];
  c.streamerz.chat(l => seen.push([l.msgId, c.streamerz.testing]), { history: 10 });
  c.flushNextTimer();
  c.live("Line", msg("1"));
  c.live("Test", { events: [["Chat.Line", msg("test")]] }, "Test");
  assert.deepEqual(seen, [["test", true]]);
  await c.fail(new Error("offline"));
  c.live("Line", msg("2"));
  assert.deepEqual(seen, [["test", true], ["1", false], ["2", false]]);
});

test("avatars cache evicts old entries and retries after transient errors", async () => {
  let failOnce = true;
  const { streamerz, state } = loadClient({
    fetchHandler: async body => {
      if (body.userId === "flaky" && failOnce) {
        failOnce = false;
        throw new Error("offline");
      }
      return { json: async () => ({ ok: true, url: "https://cdn.example/" + body.userId + ".png" }) };
    },
  });

  // Transient error returns "" without permanently poisoning the cache.
  assert.equal(await streamerz.avatar({ platform: "twitch", userId: "flaky" }), "");
  assert.equal(await streamerz.avatar({ platform: "twitch", userId: "flaky" }), "https://cdn.example/flaky.png");

  // Fill past 500 entries and verify the oldest key is evicted and re-fetched.
  for (let i = 0; i < 501; i++) {
    await streamerz.avatar({ platform: "twitch", userId: "u" + i });
  }
  const before = state.calls.length;
  await streamerz.avatar({ platform: "twitch", userId: "u0" });
  assert.equal(state.calls.length, before + 1);
});

test("animate cancels prior out animation, prunes detached elements, and guards prototype keys", async () => {
  const enter = { name: "fade", durationMs: 0, delayMs: 0, easing: "ease-out" };
  const leave = { name: "fade", durationMs: 200, delayMs: 0, easing: "ease-in" };
  const { streamerz, state, flushNextTimer } = loadClient({
    config: { server: "http://127.0.0.1:7474", settings: { enter, leave }, controls: {}, group: "Demo", token: "tok" },
  });

  const el = makeElement("div");
  const outPromise = streamerz.animate(el, streamerz.settings.leave, { out: true });
  assert.equal(el._animations.length, 1);
  assert.equal(el._animations[0].opts.fill, "forwards");
  el._animations[0].finish();
  await outPromise;

  // Next enter animation must cancel the lingering forwards-filled leave animation.
  const inPromise = streamerz.animate(el, streamerz.settings.enter);
  assert.equal(el._animations[0].cancelled, true);
  assert.equal(el._animations[1].opts.duration, 0);
  el._animations[1].finish();
  await inPromise;

  // Prototype names like "constructor" must not throw.
  await streamerz.animate(el, { name: "constructor" });

  // Detached elements are pruned on Play replay.
  flushNextTimer();
  const ws = state.sockets.at(-1);
  const removed = makeElement("div");
  const live = makeElement("div");
  streamerz.animate(removed, streamerz.settings.enter);
  removed.isConnected = false;
  streamerz.animate(live, streamerz.settings.enter);
  const removedCount = removed._animations.length;
  const liveCount = live._animations.length;
  ws.onmessage({ data: JSON.stringify({ event: { source: "Play", type: "Demo" }, data: { name: "enter" } }) });
  assert.equal(removed._animations.length, removedCount);
  assert.equal(live._animations.length, liveCount + 1);
});

test("line omits empty img.src for pending avatars and escapes chat text as text nodes", () => {
  const { streamerz } = loadClient({
    fetchHandler: async () => ({ json: async () => ({ ok: true, url: "" }) }),
  });
  const el = streamerz.line(
    { platform: "twitch", user: "<b>alice</b>", userId: "test-1", text: "<img src=x onerror=alert(1)>", parts: [{ t: "<script>x()</script>" }] },
    { avatar: true },
  );
  const head = el.children[0];
  const avatarImg = head.children.find(c => c.className === "sz-avatar");
  assert.equal(avatarImg._srcSet, 0);
  assert.equal(avatarImg.hidden, true);
  const textSpan = el.children[1];
  assert.deepEqual(textSpan.children, ["<script>x()</script>"]);
});

test("control ignores Object.prototype keys and keeps streamerz.controls in sync", () => {
  const { streamerz, state, flushNextTimer } = loadClient({
    config: { server: "http://127.0.0.1:7474", settings: {}, controls: { show: true }, group: "Demo", token: "tok" },
  });
  let protoFired = false;
  streamerz.control("toString", () => { protoFired = true; });
  assert.equal(protoFired, false);

  const got = [];
  streamerz.control("show", (v, old) => got.push([v, old]));
  assert.deepEqual(got, [[true, undefined]]);

  flushNextTimer();
  state.sockets[0].onmessage({
    data: JSON.stringify({ event: { source: "Control", type: "Demo" }, data: { name: "show", value: false, old: true } }),
  });
  assert.equal(streamerz.controls.show, false);
  assert.deepEqual(got, [[true, undefined], [false, true]]);
});

test("css sanitizes quotes, backslashes, semicolons and newlines", () => {
  const { streamerz } = loadClient();
  const out = streamerz.css({
    font: 'Inter"; background:url(x)\\\n',
    size: 24,
    weight: 700,
    color: "#fff; position:fixed",
    outline: 2,
    outlineColor: "#000\n;color:red",
    shadow: true,
  });
  const decls = out.split(";").map(s => s.trim()).filter(Boolean);
  assert.equal(decls.length, 7);
  assert.equal(decls.some(d => d.startsWith("background:") || d.startsWith("position:")), false);
  assert.equal(out.includes("\n"), false);
  assert.match(out, /font-size: 24px/);
  assert.match(out, /font-weight: 700/);
});

test("Test, Draft, Settings and Sound messages follow the overlay contract", () => {
  const { streamerz, state, flushNextTimer } = loadClient({
    config: { server: "http://127.0.0.1:7474", settings: { title: "Hi" }, controls: {}, group: "Demo", token: "tok" },
    search: "?preview=1",
  });
  assert.equal(streamerz.preview, true);
  flushNextTimer();
  const ws = state.sockets[0];

  // Draft with only extraCss does not reload even without onSettings.
  ws.onmessage({ data: JSON.stringify({ event: { source: "Draft", type: "Demo" }, data: { title: "Hi", extraCss: "body{color:red}" } }) });
  assert.equal(state.reloaded, 0);

  // Draft with other setting reloads when page has no onSettings listener.
  ws.onmessage({ data: JSON.stringify({ event: { source: "Draft", type: "Demo" }, data: { title: "Bye" } }) });
  assert.equal(state.reloaded, 1);

  // Preview ignores Settings events (drafts arrive via Draft).
  const settingsSeen = [];
  streamerz.onSettings(s => settingsSeen.push(s.title));
  flushNextTimer();
  const ws2 = state.sockets.at(-1);
  ws2.onmessage({ data: JSON.stringify({ event: { source: "Settings", type: "Demo" }, data: { title: "Saved" } }) });
  assert.deepEqual(settingsSeen, ["Hi"]);

  // Test sets streamerz.testing only while firing handlers.
  let wasTesting = false;
  streamerz.on("score", () => { wasTesting = streamerz.testing; });
  flushNextTimer();
  const ws3 = state.sockets.at(-1);
  ws3.onmessage({ data: JSON.stringify({ event: { source: "Test", type: "Demo" }, data: { topics: { score: 7 }, events: [] } }) });
  assert.equal(wasTesting, true);
  assert.equal(streamerz.testing, false);

  // Sound and SoundStop manage audio elements.
  ws3.onmessage({ data: JSON.stringify({ event: { source: "Sound", type: "Demo" }, data: { url: "/overlays/-/speech/1", volume: 0.5, name: "Alert" } }) });
  assert.equal(state.audios.length, 1);
  assert.equal(state.audios[0].url, "http://127.0.0.1:7474/overlays/-/speech/1");
  assert.equal(state.audios[0].volume, 0.5);
  ws3.onmessage({ data: JSON.stringify({ event: { source: "SoundStop", type: "Demo" }, data: { name: "alert" } }) });
  assert.equal(state.audios[0].paused, true);
});

test("streamerz.d.ts declares every client.js API member and matches runtime payload shapes", () => {
  const types = readFileSync(new URL("../assets/overlays/streamerz.d.ts", import.meta.url), "utf8");
  const guide = readFileSync(new URL("../docs/OVERLAYS.md", import.meta.url), "utf8");
  const objectPart = CLIENT_SRC.split("const streamerz = {")[1];
  const calls = [];
  for (const line of objectPart.split("\n")) {
    if (!line.startsWith("    ")) continue;
    const rest = line.slice(4);
    if (rest.startsWith(" ") || rest.startsWith("//") || rest.startsWith("}")) continue;
    const m = /^([A-Za-z0-9]+)([:(,])/.exec(rest);
    if (m) calls.push(m[1]);
  }
  assert.ok(calls.length >= 25, "extracted client API members: " + calls.join(", "));
  for (const call of calls) {
    assert.ok(
      types.includes(`    ${call}(`) || types.includes(`    readonly ${call}:`),
      `streamerz.d.ts missing declaration for ${call}`,
    );
    if (call !== "group" && call !== "state") {
      assert.ok(guide.includes(`streamerz.${call}`), `docs/OVERLAYS.md missing streamerz.${call}`);
    }
  }
  assert.match(types, /deadlineMs:\s*number \| null;/);
  assert.match(types, /interface Ad \{/);
  assert.match(types, /on\(topic: "ad"/);
  assert.match(types, /badges\?: Badge\[\];/);
  assert.match(types, /msgId\?: string;/);
});

test("guide.html escapes double quotes in markdown link URLs", () => {
  const html = readFileSync(new URL("../assets/overlays/guide.html", import.meta.url), "utf8");
  const script = html.match(/<script>([\s\S]*?)<\/script>/)[1];
  const page = { innerHTML: "" }, nav = { innerHTML: "" };
  const md = '[click](https://example.com/"onclick="alert(1))';
  vm.runInNewContext(script.replace("__GUIDE__", JSON.stringify(md)), { page, nav });
  assert.equal(page.innerHTML.includes('"onclick='), false);
  assert.match(page.innerHTML, /&quot;onclick=&quot;/);
});

test("controls.html syncs focused choices, guards missing options, and skips invalid numbers", () => {
  const html = readFileSync(new URL("../assets/overlays/controls.html", import.meta.url), "utf8");
  const script = html.match(/<script>([\s\S]*?)<\/script>/)[1];
  const defs = [
    { name: "mode", label: "Mode", kind: "choice" },
    { name: "count", label: "Count", kind: "number" },
    { name: "level", label: "Level", kind: "slider", min: 0, max: 10, step: 1 },
  ];
  const list = makeElement("main");
  const handlers = new Map();
  const sent = [];
  const document = {
    activeElement: null,
    getElementById: id => (id === "defs" ? { textContent: JSON.stringify(defs) } : null),
    createElement: tag => makeElement(tag),
  };
  const streamerz = {
    control: Object.assign(
      (name, fn) => { handlers.set(name, fn); },
      { set: async (name, value) => { sent.push([name, value]); } },
    ),
  };
  vm.runInNewContext(script, { window: {}, document, list, streamerz, console });

  // Choice updates even when focused.
  const select = list.children[0].children[1];
  document.activeElement = select;
  handlers.get("mode")("Fast");
  assert.equal(select.value, "Fast");

  // Number skips empty/NaN edits and suppresses remote updates while typing.
  const num = list.children[1].children[1];
  num.value = "";
  num.onchange();
  num.value = "abc";
  num.onchange();
  assert.deepEqual(sent, []);
  num.value = "42";
  num.onchange();
  assert.deepEqual(sent, [["count", 42]]);
  document.activeElement = num;
  handlers.get("count")(99);
  assert.equal(num.value, "42");
});

test("board.html resets button title after recovery and debounces rapid clicks", async () => {
  const html = readFileSync(new URL("../assets/overlays/board.html", import.meta.url), "utf8");
  const script = html.match(/<script>([\s\S]*?)<\/script>/)[1];
  const padsEl = makeElement("main");
  const timers = new Map();
  let nextTimer = 0;
  let responses = [{ ok: false, error: "busy" }, { ok: true }];
  const document = {
    body: { prepend() {} },
    getElementById: id => (id === "pads" ? padsEl : null),
    createElement: tag => makeElement(tag),
  };
  const code = script
    .replace("__PADS__", JSON.stringify([{ id: "p1", label: "Horn" }]))
    .replace("__TOKEN__", "tok");
  vm.runInNewContext(code, {
    document,
    fetch: async () => ({ json: async () => responses.shift() }),
    setTimeout(fn, ms) { const id = ++nextTimer; timers.set(id, { fn, ms }); return id; },
    clearTimeout(id) { timers.delete(id); },
  });

  const btn = padsEl.children[0];
  btn.onclick();
  await new Promise(r => setImmediate(r));
  assert.equal(btn.title, "busy");
  assert.equal(timers.size, 1);

  btn.onclick();
  await new Promise(r => setImmediate(r));
  assert.equal(btn.title, "Horn");
  assert.equal(timers.size, 1);
  [...timers.values()][0].fn();
  assert.equal(btn.classList.contains("on"), false);
});

test("wildcard topics and bare sources receive live events", () => {
  const { streamerz, state, flushNextTimer } = loadClient();
  const got = [];
  streamerz.on("*", v => got.push(v));
  streamerz.event("Twitch", v => got.push(v));
  flushNextTimer();
  const ws = state.sockets.at(-1);
  ws.onmessage({ data: JSON.stringify({ event: { source: "Overlay", type: "score" }, data: 1 }) });
  ws.onmessage({ data: JSON.stringify({ event: { source: "Twitch", type: "Follow" }, data: 2 }) });
  assert.deepEqual(got, [1, 2]);
});

test("replayed settings and controls only notify changes with previous value", () => {
  const { streamerz, state, flushNextTimer } = loadClient({ config: { server: "", group: "Demo", token: "", settings: { title: "Hi" }, controls: { show: true } } });
  const settings = [], controls = [];
  streamerz.onSettings(s => settings.push(s.title));
  streamerz.control("show", (v, old) => controls.push([v, old]));
  flushNextTimer();
  const ws = state.sockets.at(-1);
  const send = (source, data) => ws.onmessage({ data: JSON.stringify({ event: { source, type: "Demo" }, data, replay: true }) });
  send("Settings", { title: "Hi" });
  send("Control", { name: "show", value: true });
  send("Settings", { title: "Bye" });
  send("Control", { name: "show", value: false });
  assert.deepEqual(settings, ["Hi", "Bye"]);
  assert.deepEqual(controls, [[true, undefined], [false, true]]);
});

test("line renders tags and costs on messages and alerts", () => {
  const { streamerz } = loadClient();
  for (const event of [undefined, "redeemed"]) {
    const line = streamerz.line({ platform: "twitch", user: "Ana", tag: "First", cost: 500, costIcon: "gem", event });
    assert.equal(line.children.find(e => e.className === "sz-tag").textContent, "First");
    const cost = line.children.find(e => e.className === "sz-cost");
    assert.equal(cost.children[0].className, "sz-icon");
    assert.equal(cost.children[1].className, "sz-count");
    assert.equal(cost.children[1].textContent, "500");
  }
});

test("line draws a platform's labels as they are, on their side of the name", () => {
  const { streamerz } = loadClient();
  const line = streamerz.line({
    platform: "tiktok", user: "Ana", parts: [{ e: "Wave", u: "https://x/wave.png", w: 1.6 }],
    badges: [
      { key: "fans", label: "Fan club", url: "https://x/fans.png", text: "Zong", back: "#b43a1c", edge: "#ffffff" },
      { key: "vip", label: "VIP", url: "https://x/vip.png" },
      { key: "host", label: "Host", text: "Host", back: "#202021", after: true },
    ],
  }, { platform: false });
  const [fans, vip, name, host] = line.children[0].children;
  assert.deepEqual([fans.className, vip.className, name.className, host.className],
    ["sz-badge sz-pill", "sz-badge", "sz-name", "sz-badge sz-pill"]);
  assert.equal(fans.children[0].src, "https://x/fans.png");
  assert.equal(fans.children[1], "Zong");
  assert.equal(fans.style.background, "#b43a1c");
  assert.equal(fans.style.border, "1px solid #ffffff");
  // Words of its own and no picture: only the words.
  assert.deepEqual(host.children, ["Host"]);
  // An emote has its shape before its picture comes.
  assert.equal(line.children[1].children[0].style.aspectRatio, "auto 1.6");
});

test("offEvent keeps other listeners and removes the topic from the connection after the last one", () => {
  const { streamerz, state, flushNextTimer } = loadClient();
  const a = () => assert.fail("removed likes listener called");
  let count = 0;
  const b = () => count++;
  streamerz.event("TikTok.Like", a).event("TikTok.Like", b);
  flushNextTimer();
  const ws = state.sockets.at(-1);
  streamerz.offEvent("TikTok.Like", a);
  assert.equal(state.timers.size, 0);
  ws.onmessage({data: JSON.stringify({event: {source:"TikTok", type:"Like"}, data: {likeCount:1}})});
  assert.equal(count, 1);
  streamerz.offEvent("TikTok.Like", b);
  flushNextTimer();
  assert.equal(ws.closed, true);
  assert.ok(!new URL(state.sockets.at(-1).url).searchParams.getAll("event").includes("TikTok.Like"));
});

test("Play preserves exit direction and reveals hidden elements", () => {
  const leave = { name: "fade" };
  const { streamerz, state, flushNextTimer } = loadClient({ config: { server: "", group: "Demo", token: "", settings: { leave }, controls: {} } });
  const el = makeElement("div");
  streamerz.animate(el, streamerz.settings.leave, { out: true });
  el.hidden = true;
  flushNextTimer();
  state.sockets.at(-1).onmessage({ data: JSON.stringify({ event: { source: "Play", type: "Demo" }, data: { name: "leave" } }) });
  assert.equal(el.hidden, false);
  assert.equal(el._animations.at(-1).opts.direction, "reverse");
});

test("saved settings never reload a page: a page's own streamerz.set would reload it on each", () => {
  const { streamerz, state, flushNextTimer } = loadClient({ config: { server: "", group: "Demo", token: "", settings: { title: "Hi" }, controls: {} } });
  streamerz.on("viewers", () => {});
  flushNextTimer();
  state.sockets.at(-1).onmessage({ data: JSON.stringify({ event: { source: "Settings", type: "Demo" }, data: { title: "Bye" } }) });
  assert.equal(state.reloaded ?? 0, 0);
  assert.equal(streamerz.settings.title, "Bye");
});

test("declarations expose control replies and line payload fields", () => {
  const types = readFileSync(new URL("../assets/overlays/streamerz.d.ts", import.meta.url), "utf8");
  for (const part of ["value?: unknown", "platforms: Platform[]", "costIcon?: string", "pending?: boolean", "old: boolean | undefined"]) assert.ok(types.includes(part));
});

test("subscription parameters preserve commas and settings paths use the server", () => {
  const { streamerz, state, flushNextTimer } = loadClient({ config: {
    server: "http://example.test", group: "One, Two", token: "tok", controls: {},
    settings: { sound: { file: "/overlays/One/sound.ogg" } },
  }});
  assert.equal(streamerz.settings.sound.file, "http://example.test/overlays/One/sound.ogg");
  streamerz.on("one,two", () => {});
  streamerz.event("Twitch.Follow", () => {});
  streamerz.event("Settings.One, Two", () => {});
  flushNextTimer();
  const q = new URL(state.sockets[0].url).searchParams;
  assert.deepEqual(q.getAll("topic"), ["one,two"]);
  assert.deepEqual(q.getAll("event"), ["Twitch.Follow", "Settings.One, Two"]);
  state.sockets[0].onmessage({data: JSON.stringify({event: {source: "Settings", type: "One, Two"}, data: { sound: { file: "/overlays/One/new.ogg" } }})});
  assert.equal(streamerz.settings.sound.file, "http://example.test/overlays/One/new.ogg");
});

test("events under their older names still reach the page, live and from Test", () => {
  const { streamerz, state, flushNextTimer } = loadClient();
  const got = [];
  const renamed = {
    "ObsStudio.SceneChanged": ["Obs", "SceneChanged"],
    "Inputs.KeyPress": ["Inputs", "InputKeyPress"],
    "Inputs.MouseClick": ["Inputs", "InputMouseClick"],
    "Twitch.FirstWords": ["Twitch", "FirstWord"],
    "StreamerbotRemote.InstanceSignal": ["StreamerBotRemote", "InstanceSignal"],
    "Misc.ClipboardChanged": ["System", "ClipboardChanged"],
    "Webhook.CustomWebhook": ["StreamerBot", "CustomWebook"],
  };
  for (const old of Object.keys(renamed)) streamerz.event(old, (data, name) => got.push([old, data, name]));
  const sources = [];
  streamerz.event("ObsStudio.*", (data, name) => sources.push(name));
  streamerz.event("StreamerbotRemote", (data, name) => sources.push(name));
  // Names that were never renamed, or are prototype keys, stay as they are.
  streamerz.event("constructor", () => {});
  flushNextTimer();
  const ws = state.sockets.at(-1);
  const q = new URL(ws.url).searchParams.getAll("event");
  assert.ok(q.includes("Obs.SceneChanged") && q.includes("Obs.*") && q.includes("StreamerBotRemote") && q.includes("constructor"));
  for (const [old, [source, type]] of Object.entries(renamed)) {
    ws.onmessage({ data: JSON.stringify({ event: { source, type }, data: { old } }) });
  }
  // Data made in the page's own context: compared as JSON.
  const plain = v => JSON.parse(JSON.stringify(v));
  assert.deepEqual(plain(got), Object.entries(renamed).map(([old, [source, type]]) => [old, { old }, source + "." + type]));
  assert.deepEqual(sources, ["Obs.SceneChanged", "StreamerBotRemote.InstanceSignal"]);
  // A template's Test may still name an event the old way.
  got.length = 0;
  ws.onmessage({ data: JSON.stringify({ event: { source: "Test", type: "Demo" }, data: { events: [["ObsStudio.SceneChanged", { sceneName: "Intro" }]] } }) });
  assert.deepEqual(plain(got), [["ObsStudio.SceneChanged", { sceneName: "Intro" }, "Obs.SceneChanged"]]);
});

test("words applies emote modifiers, stacks zero-width overlays, and renders cheermote bits", () => {
  const { streamerz } = loadClient();
  const frag = streamerz.words({
    parts: [
      { e: "Kappa", u: "https://e/kappa", mods: ["flipX", "wide", "cursed"], over: [{ e: "PETPET", u: "https://e/pet" }] },
      { t: " " },
      { e: "Cheer100", u: "https://e/cheer", bits: 100, color: "#9c3ee8" },
    ],
  });
  assert.equal(frag.children.length, 3);
  const stack = frag.children[0];
  assert.equal(stack.className, "sz-emote-stack");
  assert.equal(stack.children.length, 2);
  assert.equal(stack.children[0].style.transform, "scaleX(-1) scaleX(2)");
  assert.ok(stack.children[0].style.filter.includes("contrast(2.5)"));
  assert.equal(stack.children[1].className, "sz-emote sz-emote-over");
  assert.equal(stack.children[1].style.transform, "scaleX(-1)");
  const cheer = frag.children[2];
  assert.equal(cheer.className, "sz-cheer");
  assert.equal(cheer.children[1].className, "sz-bits");
  assert.equal(cheer.children[1].textContent, "100");
  assert.equal(cheer.children[1].style.color, "#9c3ee8");
});

test("the Stream page can read a value without writing twice or sending chat", async () => {
  const { streamerz, state } = loadClient({ search: "?stage=1" });
  await streamerz.set("score", 1);
  await streamerz.say("hello");
  await streamerz.run("start");
  await streamerz.control.set("visible", false);
  assert.equal(state.calls.length, 0);
  await streamerz.get("score");
  assert.equal(state.calls.length, 1);
});

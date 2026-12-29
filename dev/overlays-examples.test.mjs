// Run with node --test dev/overlays-examples.test.mjs. No browser or running app needed.
import { test } from "node:test";
import assert from "node:assert/strict";
import vm from "node:vm";
import { readdirSync, readFileSync } from "node:fs";

function readExample(rel) {
  const html = readFileSync(new URL("../assets/examples/" + rel, import.meta.url), "utf8");
  const scripts = [...html.matchAll(/<script>([\s\S]*?)<\/script>/g)];
  return { html, script: scripts.at(-1)[1] };
}

function makeEl(tag, id = "") {
  const classes = new Set();
  const styles = Object.create(null);
  const listeners = new Map();
  const el = {
    tagName: tag.toUpperCase(),
    id,
    className: "",
    textContent: "",
    innerHTML: "",
    value: "",
    hidden: false,
    disabled: false,
    offsetWidth: 100,
    offsetHeight: 40,
    clientWidth: 400,
    clientHeight: 300,
    scrollHeight: 300,
    scrollTop: 0,
    dataset: {},
    children: [],
    parentNode: null,
    get isConnected() { return this._connected !== false; },
    get firstChild() { return this.children[0] || null; },
    get firstElementChild() { return this.children.find(c => typeof c !== "string") || null; },
    get lastElementChild() { return [...this.children].reverse().find(c => typeof c !== "string") || null; },
    style: {
      cssText: "",
      setProperty(k, v) { styles[k] = v; },
      getPropertyValue(k) { return styles[k] || ""; },
      _styles: styles,
    },
    classList: {
      add(...cs) { cs.forEach(c => classes.add(c)); },
      remove(...cs) { cs.forEach(c => classes.delete(c)); },
      contains(c) { return classes.has(c); },
      toggle(c, force) {
        if (force === undefined) return classes.has(c) ? (classes.delete(c), false) : (classes.add(c), true);
        if (force) classes.add(c); else classes.delete(c);
        return !!force;
      },
    },
    append(...nodes) {
      for (const n of nodes) {
        if (n && typeof n === "object") {
          if (n._fragment) { this.append(...n.children); continue; }
          n.parentNode = this;
          n._connected = true;
        }
        this.children.push(n);
      }
    },
    prepend(...nodes) {
      for (const n of [...nodes].reverse()) {
        if (n && typeof n === "object") { n.parentNode = this; n._connected = true; }
        this.children.unshift(n);
      }
    },
    replaceChildren(...nodes) {
      for (const c of this.children) if (c && typeof c === "object") { c.parentNode = null; c._connected = false; }
      this.children = [];
      this.append(...nodes);
    },
    remove() {
      this._connected = false;
      if (this.parentNode) {
        const idx = this.parentNode.children.indexOf(this);
        if (idx >= 0) this.parentNode.children.splice(idx, 1);
        this.parentNode = null;
      }
    },
    addEventListener(type, fn, opts) {
      const list = listeners.get(type) || [];
      list.push({ fn, once: !!opts?.once });
      listeners.set(type, list);
    },
    dispatch(type, detail = {}) {
      const list = [...(listeners.get(type) || [])];
      for (const item of list) {
        if (item.once) {
          const cur = listeners.get(type) || [];
          const i = cur.indexOf(item);
          if (i >= 0) cur.splice(i, 1);
        }
        item.fn({ target: this, ...detail });
      }
    },
    querySelector(sel) { return this.querySelectorAll(sel)[0] || null; },
    querySelectorAll(sel) {
      const parts = sel.trim().split(/\s+/);
      const matchPart = (node, part) => {
        if (!node || typeof node !== "object") return false;
        if (part.startsWith(".")) {
          const cls = part.slice(1);
          return node.classList.contains(cls) || String(node.className || "").split(/\s+/).includes(cls);
        }
        return node.tagName === part.toUpperCase();
      };
      const find = (root, part) => {
        const out = [];
        const walk = node => {
          for (const c of node.children || []) {
            if (c && typeof c === "object") {
              if (matchPart(c, part)) out.push(c);
              walk(c);
            }
          }
        };
        walk(root);
        return out;
      };
      let roots = [this];
      for (const part of parts) {
        const next = [];
        for (const r of roots) next.push(...find(r, part));
        roots = next;
      }
      return roots;
    },
    setAttribute(k, v) { this[k] = v; },
    getAttribute(k) { return this[k] ?? null; },
    removeAttribute(k) { delete this[k]; },
  };
  return el;
}

function harness({ settings = {}, ids = [], speak, say, actions, run, set, preview = false } = {}) {
  const byId = Object.create(null);
  for (const id of ids) byId[id] = makeEl("div", id);
  const timers = new Map();
  const intervals = new Map();
  const rafs = new Map();
  let nextTimer = 0, nextInterval = 0, nextRaf = 0;
  let now = 1_000_000;
  const listeners = { settings: [], chat: [], removed: [], alerts: [], topics: new Map(), events: new Map(), controls: new Map() };
  const published = [], said = [], logged = [], audios = [], ran = [], sets = [];

  class MockAudio {
    constructor(src) {
      this.src = src;
      this.volume = 1;
      this.muted = false;
      this.paused = false;
      this.ended = false;
      this.duration = 2;
      this._listeners = new Map();
      audios.push(this);
    }
    play() { this.played = true; return Promise.resolve(); }
    pause() { this.paused = true; }
    addEventListener(type, fn) { (this._listeners.get(type) || this._listeners.set(type, []).get(type)).push(fn); }
    dispatch(type) { for (const fn of this._listeners.get(type) || []) fn({ target: this }); }
  }

  class MockImage {
    addEventListener() {}
    constructor() { this.tagName = "IMG"; this.className = ""; this.style = {}; this.classList = makeEl("img").classList; }
  }

  const streamerz = {
    waitFor: work => work,
    settings: structuredClone(settings),
    group: "Demo",
    testing: false,
    preview,
    state: Object.create(null),
    platforms: {
      twitch: { name: "Twitch", color: "#9146ff" },
      youtube: { name: "YouTube", color: "#ff0033" },
      kick: { name: "Kick", color: "#53fc18" },
      tiktok: { name: "TikTok", color: "#fe2c55" },
    },
    asset: p => "http://127.0.0.1:7474/overlays/-/" + p,
    logo: p => "http://127.0.0.1:7474/overlays/-/brands/" + p + ".svg",
    icon: n => "http://127.0.0.1:7474/overlays/-/icons/" + n + ".svg",
    css: () => "",
    place: el => el,
    animate: () => Promise.resolve(),
    words: line => { const f = { _fragment: true, children: [line.text || ""] }; return f; },
    avatar: () => Promise.resolve(""),
    line: (line, options = {}) => {
      const el = makeEl("div");
      el.className = "sz-line sz-" + line.platform + (line.deleted ? " sz-deleted" : "");
      el.dataset.msg = line.msgId || "";
      el.dataset.user = line.platform + ":" + (line.userId || "");
      el.textContent = (line.user || "") + ": " + (line.text || "");
      el._options = { ...options };
      if (line.cost != null) {
        const count = makeEl("span");
        count.className = "sz-count";
        count.textContent = String(line.cost);
        el.append(count);
      }
      return el;
    },
    onSettings(fn) { listeners.settings.push(fn); fn(this.settings); return this; },
    chat(fn, opts = {}) {
      listeners.chat.push(fn);
      if (opts.removed) listeners.removed.push(opts.removed);
      return this;
    },
    alerts(fn) { listeners.alerts.push(fn); return this; },
    on(topic, fn) {
      const list = listeners.topics.get(topic) || [];
      list.push(fn);
      listeners.topics.set(topic, list);
      return this;
    },
    song(fn) { return this.on("song", fn); },
    position(s) {
      if (!s) return 0;
      const played = s.playing && s.at ? now - s.at : 0;
      return (s.positionMs || 0) + Math.max(0, played);
    },
    event(name, fn) {
      const list = listeners.events.get(name) || [];
      list.push(fn);
      listeners.events.set(name, list);
      return this;
    },
    offEvent(name, fn) {
      listeners.events.set(name, (listeners.events.get(name) || []).filter(listener => listener !== fn));
      return this;
    },
    control(name, fn) {
      const list = listeners.controls.get(name) || [];
      list.push(fn);
      listeners.controls.set(name, list);
      return this;
    },
    publish(topic, value) { published.push({ topic, value }); return Promise.resolve(); },
    say(text, opts) {
      said.push({ text, opts });
      return say ? say(text, opts) : Promise.resolve();
    },
    log(text) { logged.push(text); return Promise.resolve(); },
    speak(text, opts) { return speak ? speak(text, opts) : Promise.resolve(new MockAudio("/speech/1")); },
    actions() { return actions ? actions() : Promise.resolve([]); },
    run(action, args) {
      ran.push({ action, args });
      return run ? run(action, args) : Promise.resolve();
    },
    set(name, value) {
      sets.push({ name, value });
      return set ? set(name, value) : Promise.resolve();
    },
  };

  const document = {
    body: makeEl("body"),
    documentElement: makeEl("html"),
    getElementById: id => byId[id] || null,
    createElement: tag => makeEl(tag),
    createElementNS: (_, tag) => makeEl(tag),
  };

  const window = {};
  const globals = {
    window,
    document,
    streamerz,
    Audio: MockAudio,
    Image: MockImage,
    URL,
    location: { href: "http://127.0.0.1:7474/overlays/Demo/index.html" },
    innerWidth: 1280,
    innerHeight: 720,
    Date: Object.assign(function (...a) { return new Date(...a); }, { now: () => now }),
    performance: { now: () => now },
    getComputedStyle: () => ({ fontSize: "24px" }),
    setTimeout(fn, ms) { const id = ++nextTimer; timers.set(id, { fn, ms, at: now + (ms || 0) }); return id; },
    clearTimeout(id) { timers.delete(id); },
    setInterval(fn, ms) { const id = ++nextInterval; intervals.set(id, { fn, ms }); return id; },
    clearInterval(id) { intervals.delete(id); },
    requestAnimationFrame(fn) { const id = ++nextRaf; rafs.set(id, fn); return id; },
    cancelAnimationFrame(id) { rafs.delete(id); },
    addEventListener() {},
    console,
    ...byId,
  };

  const ctx = vm.createContext(globals);
  return {
    ctx, window, document, streamerz, byId, timers, intervals, rafs, listeners,
    published, said, logged, audios, ran, sets, MockAudio,
    advance(ms) { now += ms; },
    setNow(t) { now = t; },
    runDueTimers() {
      for (const [id, t] of [...timers.entries()]) {
        if (t.at <= now) { timers.delete(id); t.fn(); }
      }
    },
    emitSettings(next) {
      Object.assign(streamerz.settings, next);
      for (const fn of listeners.settings) fn(streamerz.settings);
    },
    replaceSettings(next) {
      for (const k of Object.keys(streamerz.settings)) delete streamerz.settings[k];
      Object.assign(streamerz.settings, structuredClone(next));
      for (const fn of listeners.settings) fn(streamerz.settings);
    },
    emitTopic(topic, val, old = false) {
      for (const fn of listeners.topics.get(topic) || []) fn(val, old);
    },
    emitEvent(name, val) {
      for (const fn of listeners.events.get(name) || []) fn(val, name);
    },
    emitControl(name, val, old) {
      for (const fn of listeners.controls.get(name) || []) fn(val, old);
    },
    emitChat(line) { for (const fn of listeners.chat) fn(line); },
    emitRemoved(r) { for (const fn of listeners.removed) fn(r); },
    emitAlert(a) { for (const fn of listeners.alerts) fn(a); },
  };
}

test("alert-box: queue never deadlocks without animationend, mutes voice, and guards prototype keys", async () => {
  const { script } = readExample("alert-box/files/index.html");
  let resolveSpeak;
  const h = harness({
    ids: ["stage", "extra"],
    settings: {
      platforms: ["twitch", "tiktok"],
      mode: "One at a time",
      gap: 0,
      animMs: 200,
      animOut: "Fade",
      volume: 100,
      untilSound: true,
      cardHtml: "<b>%user%</b> <i>%constructor%</i>",
      rules: [
        { when: "Follow", from: "Any", min: 0, max: 0, text: "%user% followed", sound: "chime.wav", say: "Hi %user%", volume: 80, seconds: 2, weight: 1 },
        { when: "TikTok gift", from: "Any", min: 0, max: 0, text: "%user% sent %gift%", sound: "", say: "", volume: 80, seconds: 2, weight: 1 },
      ],
    },
    speak: () => new Promise(r => { resolveSpeak = r; }),
  });
  vm.runInContext(script, h.ctx);

  // Take two alerts; first shows, second waits.
  h.emitAlert({ kind: "follow", platform: "twitch", user: "<img onerror=x>", args: {} });
  h.emitAlert({ kind: "follow", platform: "twitch", user: "Bob", args: {} });
  assert.equal(h.window.alertBox.showing.length, 1);
  assert.equal(h.window.alertBox.waiting.length, 1);
  // Card HTML escapes user input and leaves prototype names untouched.
  const card = h.byId.stage.children[0];
  assert.equal(card.innerHTML.includes("<img"), false);
  assert.match(card.innerHTML, /&#60;img onerror=x&#62;/);
  assert.match(card.innerHTML, /%constructor%/);

  // Non-finite audio duration must not shorten the alert timer to 0ms.
  const audio = h.audios[0];
  audio.duration = Infinity;
  audio.onloadedmetadata();
  assert.equal(h.window.alertBox.showing.length, 1);

  // Voice arrives and mute control mutes both audio and voice.
  const voice = new h.MockAudio("/speech/1");
  voice.durationMs = 1500;
  resolveSpeak(voice);
  await new Promise(r => setImmediate(r));
  h.window.alertBox.control({ do: "mute" });
  assert.equal(audio.muted, true);
  assert.equal(voice.muted, true);
  h.window.alertBox.control({ do: "unmute" });
  assert.equal(audio.muted, false);
  assert.equal(voice.muted, false);

  // Skip without firing animationend: fallback timer must advance the queue to Bob.
  h.window.alertBox.control({ do: "skip" });
  h.advance(500);
  h.runDueTimers();
  assert.equal(h.window.alertBox.showing.length, 1);
  assert.equal(h.window.alertBox.showing[0].a.user, "Bob");
  assert.equal(h.window.alertBox.waiting.length, 0);

  // A TikTok combo arriving while the prior combo card is already leaving starts a new alert.
  h.window.alertBox.control({ do: "clear" });
  h.advance(500);
  h.runDueTimers();
  h.emitAlert({ kind: "gift", platform: "tiktok", user: "Dee", userId: "d1", args: { giftId: 1, giftName: "Rose", repeatCount: 1 } });
  h.window.alertBox.control({ do: "skip" }); // now leaving, not yet gone
  h.emitAlert({ kind: "gift", platform: "tiktok", user: "Dee", userId: "d1", args: { giftId: 1, giftName: "Rose", repeatCount: 2 } });
  assert.equal(h.window.alertBox.waiting.length, 1);
});

// An alert with a sound and words to say, whose sound plays as `play` says.
function sayingAlert(play) {
  const { script } = readExample("alert-box/files/index.html");
  let resolveSpeak;
  const h = harness({
    ids: ["stage", "extra"],
    settings: {
      mode: "One at a time", animOut: "None",
      rules: [{ when: "Follow", from: "Any", sound: "chime.wav", say: "Hi %user%", seconds: 2 }],
    },
    speak: () => new Promise(r => { resolveSpeak = r; }),
  });
  const Base = h.MockAudio;
  h.ctx.Audio = class extends Base { play() { super.play(); return play(); } };
  vm.runInContext(script, h.ctx);
  h.emitAlert({ kind: "follow", platform: "twitch", user: "Ana", args: {} });
  const voice = new Base("/speech/1");
  let starts = 0;
  voice.play = () => { starts++; return Promise.resolve(); };
  return {
    h, voice, sound: h.audios[0],
    speak: async () => { resolveSpeak(voice); await new Promise(r => setImmediate(r)); },
    starts: () => starts,
  };
}

test("alert-box: speaks once when the rule's sound is refused, before or after the voice is ready", async () => {
  const early = sayingAlert(() => Promise.reject(new Error("no such file")));
  await new Promise(r => setImmediate(r));
  await early.speak();
  // The element reports the same failure as an event: still one voice.
  early.sound.dispatch("error");
  await new Promise(r => setImmediate(r));
  assert.equal(early.starts(), 1);

  let reject;
  const late = sayingAlert(() => new Promise((_, r) => { reject = r; }));
  await late.speak();
  assert.equal(late.starts(), 0, "the voice waits for the sound");
  reject(new Error("no such file"));
  await new Promise(r => setImmediate(r));
  assert.equal(late.starts(), 1);
});

test("alert-box: speaks once after a sound that fails midway, or that ends", async () => {
  for (const events of [["error", "error"], ["ended", "error"]]) {
    const a = sayingAlert(() => Promise.resolve());
    await a.speak();
    assert.equal(a.starts(), 0, "the voice waits for the sound");
    for (const name of events) a.sound.dispatch(name);
    await new Promise(r => setImmediate(r));
    assert.equal(a.starts(), 1, events.join(" then "));
  }
});

test("alert-box: an alert that left stays silent when pausing its sound rejects play()", async () => {
  let reject;
  const a = sayingAlert(() => new Promise((_, r) => { reject = r; }));
  await a.speak();
  a.h.window.alertBox.control({ do: "skip" });
  reject(new Error("aborted by pause()"));
  await new Promise(r => setImmediate(r));
  assert.equal(a.starts(), 0);
});

test("chat-aloud: serializes async speak calls, cancels on disable/skip, and bounds queue", async () => {
  const { script } = readExample("chat-aloud/files/index.html");
  const pending = [];
  const h = harness({
    ids: ["caption"],
    settings: { platforms: ["twitch"], prefix: "%user% says", volume: 100, skipCommands: true, skipLinks: true, maxLength: 200 },
    speak: text => new Promise(resolve => {
      const a = new h.MockAudio("/speech/" + pending.length);
      pending.push({ text, audio: a, resolve: () => resolve(a) });
    }),
  });
  vm.runInContext(script, h.ctx);

  // Two messages arrive while first speak() is still pending: second must wait, not overlap.
  h.emitChat({ platform: "twitch", user: "a$&b", text: "first message" });
  h.emitChat({ platform: "twitch", user: "bob", text: "second message" });
  assert.equal(pending.length, 1);
  assert.equal(pending[0].text, "a$&b says first message");

  // Turning reading off while synthesis is in flight cancels playback and clears the queue.
  h.emitControl("on", false);
  pending[0].resolve();
  await new Promise(r => setImmediate(r));
  assert.equal(pending[0].audio.played, undefined);
  assert.equal(pending.length, 1);

  // Messages arriving while off are dropped.
  h.emitChat({ platform: "twitch", user: "carol", text: "ignored while off" });
  h.emitControl("on", true);
  assert.equal(pending.length, 1);
});

// Read chat aloud, with every synthesis held until the test lets it finish.
function reading() {
  const { script } = readExample("chat-aloud/files/index.html");
  const pending = [];
  const h = harness({
    ids: ["caption"],
    speak: text => new Promise(resolve => {
      const audio = new h.MockAudio("/speech/" + pending.length);
      pending.push({ text, audio, resolve: () => resolve(audio) });
    }),
  });
  vm.runInContext(script, h.ctx);
  const say = text => h.emitChat({ platform: "twitch", user: "ana", text });
  return { h, pending, say };
}

test("chat-aloud: Skip during synthesis goes on to the waiting line", async () => {
  const { h, pending, say } = reading();
  say("first");
  say("second");
  h.emitControl("skip", 2, 1);
  pending[0].resolve();
  await new Promise(r => setImmediate(r));
  assert.equal(pending[0].audio.played, undefined);
  assert.equal(pending.length, 2);
  assert.equal(pending[1].text, "second");
});

test("chat-aloud: Reading off then on during synthesis reads what came after", async () => {
  const { h, pending, say } = reading();
  say("first");
  h.emitControl("on", false);
  h.emitControl("on", true);
  say("second");
  assert.equal(pending.length, 1, "one synthesis at a time");
  pending[0].resolve();
  await new Promise(r => setImmediate(r));
  assert.equal(pending[0].audio.played, undefined);
  assert.equal(pending.length, 2);
  assert.equal(pending[1].text, "second");
});

test("chat-aloud: Skip while a line plays hides its caption", async () => {
  const { h, pending, say } = reading();
  say("first");
  pending[0].resolve();
  await new Promise(r => setImmediate(r));
  const caption = h.byId.caption;
  assert.equal(caption.hidden, false, "the caption shows while it plays");
  h.emitControl("skip", 2, 1);
  await new Promise(r => setImmediate(r));
  assert.equal(caption.hidden, true);
});

test("chat: cancels fade timers on trim and isolates cross-platform moderation", () => {
  const { script } = readExample("chat/files/index.html");
  const h = harness({
    ids: ["chat"],
    settings: { platforms: ["twitch", "kick"], max: 2, fadeAfter: 10 },
  });
  vm.runInContext(script, h.ctx);

  h.emitChat({ platform: "twitch", user: "a", userId: "1", msgId: "m1", text: "one" });
  h.emitChat({ platform: "kick", user: "b", userId: "2", msgId: "m1", text: "two" });
  assert.equal(h.timers.size, 4);

  // Deleting msgId "m1" on twitch must not remove kick's msgId "m1", and must clear twitch's timers.
  h.emitRemoved({ platform: "twitch", msgId: "m1", userId: "" });
  assert.equal(h.byId.chat.children.length, 1);
  assert.equal(h.byId.chat.children[0].dataset.user, "kick:2");
  assert.equal(h.timers.size, 2);

  // A removal that names no platform and no ids must not wipe anything.
  h.emitChat({ platform: "kick", user: "c", userId: "", msgId: "", text: "no id" });
  h.emitRemoved({ platform: "", msgId: "", userId: "" });
  assert.equal(h.byId.chat.children.length, 2);

  // Trimming when max is exceeded clears timers of trimmed messages.
  h.emitChat({ platform: "twitch", user: "d", userId: "3", msgId: "m3", text: "three" });
  assert.equal(h.byId.chat.children.length, 2);
  assert.equal(h.timers.size, 4);
});

test("chat: bounds TikTok likers, coalesces updates and emits one line per finished combo", () => {
  const h = harness({
    ids: ["chat", "likers"],
    settings: { showLikes: true, likeRows: 2, likeColumns: 5, likeSeconds: 2, likeSummary: true, newest: "At the top" },
  });
  const draw = h.streamerz.line;
  h.streamerz.line = (line, options) => {
    const el = draw(line, options);
    el.dataset.cost = line.cost;
    return el;
  };
  vm.runInContext(readExample("chat/files/index.html").script, h.ctx);
  const like = (id, count) => h.emitEvent("TikTok.Like", {
    user: "Liker " + id, userId: String(id), likeCount: count,
  });
  for (let i = 0; i < 12; ++i) like(i, 1000);
  like(11, 17);
  assert.equal(h.rafs.size, 1);
  const frame = h.rafs.values().next().value;
  frame();
  const lane = h.byId.likers;
  assert.equal(lane.children.length, 10);
  assert.equal(lane.firstChild.dataset.user, "tiktok:2");
  assert.equal(lane.lastElementChild.dataset.cost, 1017);
  const lastTile = lane.lastElementChild;
  like(11, 1);
  h.rafs.values().next().value();
  assert.equal(lane.lastElementChild, lastTile);
  assert.equal(lastTile.querySelector(".sz-count").textContent, "1018");
  assert.equal(h.timers.size, 1);
  assert.equal(h.byId.chat.children.length, 0);
  assert.equal(h.document.documentElement.style.getPropertyValue("--likes-height"), "4.25em");
  assert.match(h.document.body.className, /\btop\b/);
  h.advance(2000);
  h.runDueTimers();
  assert.equal(lane.hidden, true);
  assert.equal(h.byId.chat.children.length, 10);
  assert.equal(h.byId.chat.lastElementChild.dataset.cost, 1018);
  assert.equal(h.timers.size, 0);
  // Expired combos still in the map when a new burst hits capacity flush summaries instead of dropping silently.
  for (let i = 20; i < 30; ++i) like(i, 50);
  h.advance(2000);
  like(31, 75);
  assert.equal(h.byId.chat.children.length, 15);
  assert.equal(h.byId.chat.lastElementChild.dataset.user, "tiktok:29");
  assert.equal(h.byId.chat.lastElementChild.dataset.cost, 50);
  h.emitSettings({ showLikes: false });
  assert.equal(h.rafs.size, 0);
  assert.equal(h.timers.size, 0);
  assert.equal(lane.children.length, 0);
  assert.equal(h.listeners.events.get("TikTok.Like").length, 0);
});

test("danmaku and emote-wall: handle zero-width sources, fallback cleanup, and moderation", () => {
  const dan = readExample("danmaku/files/index.html");
  const h = harness({ ids: ["sky"], settings: { platforms: ["twitch"], speed: 5, most: 10 } });
  h.byId.sky.clientWidth = 0;
  vm.runInContext(dan.script, h.ctx);
  // Zero width + zero offsetWidth must not lock a lane with Infinity.
  const origLine = h.streamerz.line;
  h.streamerz.line = l => { const el = origLine(l); el.offsetWidth = 0; return el; };
  h.emitChat({ platform: "twitch", user: "a", userId: "1", msgId: "1", text: "hi" });
  assert.equal(h.byId.sky.children.length, 1);
  h.advance(7000);
  h.runDueTimers();
  assert.equal(h.byId.sky.children.length, 0);

  // Emote wall handles missing platforms array and cleans up on fallback timer.
  const ew = readExample("emote-wall/files/index.html");
  const h2 = harness({ ids: ["wall"], settings: { seconds: 3, most: 10 } });
  vm.runInContext(ew.script, h2.ctx);
  h2.emitChat({ platform: "twitch", user: "a", msgId: "1", parts: [{ e: "Kappa", u: "https://e/1.png" }] });
  assert.equal(h2.byId.wall.children.length, 1);
  assert.equal(h2.byId.wall.children[0].dataset.user, "twitch:");
  h2.advance(5000);
  h2.runDueTimers();
  assert.equal(h2.byId.wall.children.length, 0);
});

test("danmaku: a long message never runs into the short one ahead of it", () => {
  const h = harness({ ids: ["sky"], settings: { platforms: ["twitch"], speed: 10, most: 40 } });
  Object.assign(h.byId.sky, { clientWidth: 1000, clientHeight: 130 });
  vm.runInContext(readExample("danmaku/files/index.html").script, h.ctx);
  const line = h.streamerz.line;
  let width = 0;
  h.streamerz.line = l => { const el = line(l); el.offsetWidth = width; return el; };
  const send = (wide) => {
    width = wide;
    h.emitChat({ platform: "twitch", user: "a", userId: "1", msgId: String(Math.random()), text: "hi" });
    return h.byId.sky.children.at(-1).style.top;
  };
  // Two lanes: the short one takes a lane, and is clear of the edge two seconds later.
  const short = send(100);
  h.advance(2000);
  // A long message would catch it before the left edge, so it takes the other lane.
  assert.notEqual(send(1000), short);
  // One as slow as it can follow in the same lane.
  assert.equal(send(100), short);
});

test("now-playing: runs progress interval only while playing and ignores stale cover loads", () => {
  const { script } = readExample("now-playing/files/index.html");
  const h = harness({
    ids: ["stage", "card", "back", "cover", "words", "label", "title", "artist", "album", "progress", "now", "track", "bar", "end"],
    settings: { hideWhenPaused: false, showFor: 0 },
  });
  h.byId.back.append(makeEl("i"), makeEl("i"));
  for (const id of ["title", "artist", "album"]) h.byId[id].append(makeEl("span"));
  vm.runInContext(script, h.ctx);

  assert.equal(h.intervals.size, 0, "no interval before a song arrives");
  h.emitTopic("song", { title: "One", artist: "A", playing: true, durationMs: 120000, positionMs: 0, at: 1_000_000, cover: 'https://c/a"b.png' });
  assert.equal(h.intervals.size, 1);
  assert.equal(h.byId.cover.style.backgroundImage, 'url("https://c/a\\"b.png")');

  // Pausing stops the interval immediately.
  h.emitTopic("song", { title: "One", artist: "A", playing: false, durationMs: 120000, positionMs: 5000, at: 1_005_000 });
  assert.equal(h.intervals.size, 0);

  // Null song payload does not throw.
  h.emitTopic("song", null);
  assert.equal(h.intervals.size, 0);
});

test("now-playing: moves the bar without a layout, and rests once Show for hides the card", () => {
  const { html, script } = readExample("now-playing/files/index.html");
  assert.match(html, /#bar \{[^}]*transition: transform/);
  const h = harness({
    ids: ["stage", "card", "back", "cover", "words", "label", "title", "artist", "album", "progress", "now", "track", "bar", "end"],
    settings: { showFor: 3 },
  });
  h.byId.back.append(makeEl("i"), makeEl("i"));
  for (const id of ["title", "artist", "album"]) h.byId[id].append(makeEl("span"));
  vm.runInContext(script, h.ctx);
  const song = { title: "One", artist: "A", playing: true, durationMs: 100000, positionMs: 25000, at: 1_000_000 };
  h.emitTopic("song", song);
  assert.equal(h.byId.bar.style.transform, "translateX(-75%)");
  assert.equal(h.byId.bar.style.width, undefined);
  assert.equal(h.intervals.size, 1);
  h.advance(3000);
  h.runDueTimers();
  assert.ok(h.byId.card.classList.contains("away"));
  assert.equal(h.intervals.size, 0, "no interval behind a hidden card");
  h.emitTopic("song", { ...song, positionMs: 30000 });
  assert.equal(h.intervals.size, 0, "a seek in the same song does not bring it back");
  h.emitTopic("song", { ...song, title: "Two" });
  assert.ok(!h.byId.card.classList.contains("away"));
  assert.equal(h.intervals.size, 1, "the next song does");
});

test("clock: writes only when its text changes", () => {
  const { script } = readExample("clock/files/index.html");
  const h = harness({ ids: ["clock", "time", "label"], settings: { seconds: false } });
  let text = "", writes = 0, now = 1_000_000;
  h.ctx.Date = function () { return new Date(now); };
  Object.defineProperty(h.byId.time, "textContent", { get: () => text, set: value => { text = value; writes++; } });
  vm.runInContext(script, h.ctx);
  const tick = [...h.intervals.values()][0].fn;
  assert.equal(writes, 1);
  tick();
  assert.equal(writes, 1, "the same minute is not written again");
  now += 60_000;
  tick();
  assert.equal(writes, 2);
});

test("only bars that move at an event animate their size", () => {
  // A size that changes lays the page out for every frame: use a transform. These two move for an instant, at a
  // new follower or a vote, and their look depends on the size.
  const folder = new URL("../assets/examples/", import.meta.url);
  const pages = readdirSync(folder, { recursive: true }).filter(name => /\.(html|css)$/.test(name));
  const sized = pages.filter(name => [...readFileSync(new URL(name.replaceAll("\\", "/"), folder), "utf8").matchAll(/transition:([^;}]*)/g)]
    .some(([, value]) => value.split(/,(?![^(]*\))/).some(one => /^\s*(width|height|top|left|right|bottom)\b/.test(one) && !one.includes("steps("))));
  assert.deepEqual(sized.map(name => name.replaceAll("\\", "/")).sort(), ["goal/files/index.html", "poll/files/index.html"]);
});

test("countdown-to and starting-soon: schedule zero timers when idle or ended", () => {
  const ct = readExample("countdown-to/files/index.html");
  const h = harness({ ids: ["card", "title", "time"], settings: { target: 0, done: "Go!", title: "Soon" } });
  vm.runInContext(ct.script, h.ctx);
  assert.equal(h.intervals.size, 0);
  assert.equal(h.timers.size, 0, "idle countdown-to uses no timers");

  // Setting a future target schedules one tick, and reaching 0 stops ticking.
  h.emitSettings({ target: 1_000_000 + 2000 });
  assert.equal(h.byId.time.textContent, "0:02");
  assert.equal(h.timers.size, 1);
  h.advance(2000);
  h.runDueTimers();
  assert.equal(h.byId.time.textContent, "Go!");
  assert.equal(h.timers.size, 0, "ended countdown-to stops ticking");

  // Starting soon stops ticking once minutes reach 0.
  const ss = readExample("starting-soon/files/index.html");
  const h2 = harness({ ids: ["picture", "title", "subtitle", "clock", "dots", "music"], settings: { minutes: 0, done: "Live!" } });
  h2.byId.music.pause = () => {};
  h2.byId.music.play = () => Promise.resolve();
  vm.runInContext(ss.script, h2.ctx);
  assert.equal(h2.intervals.size, 0);
  assert.equal(h2.timers.size, 0, "starting-soon with minutes=0 runs no timers");
});

test("poll and poll dock: skip chat announcements during Test, use zero idle timers, and show dock errors", () => {
  const p = readExample("poll/files/index.html");
  const h = harness({ ids: ["stage", "poll", "clock", "question", "choices", "how"], settings: { seconds: 10, announce: true } });
  vm.runInContext(p.script, h.ctx);
  assert.equal(h.intervals.size, 0);
  assert.equal(h.timers.size, 0, "idle poll uses no timers");

  // Test poll must not announce to real chat on start or end.
  h.streamerz.testing = true;
  h.emitTopic("poll.start", "Dinner? | Pizza | Pasta", false);
  h.streamerz.testing = false;
  assert.equal(h.said.length, 0);
  assert.equal(h.timers.size, 1);
  h.emitTopic("poll.end", 1, false);
  assert.equal(h.said.length, 0);

  // Real poll announces start and winner (handling $& safely in winner text).
  h.emitTopic("poll.start", "Prize? | Win $& Cash | Hat", false);
  assert.equal(h.said.length, 1);
  h.emitChat({ platform: "twitch", user: "ana", userId: "", text: "1" });
  h.emitTopic("poll.end", 2, false);
  assert.equal(h.said.length, 2);
  assert.match(h.said[1].text, /Win \$& Cash won with 1 of 1 votes/);

  // Poll dock shows validation error outside the hidden #state box and stops ticking when over.
  const d = readExample("poll/files/dock.html");
  const h2 = harness({ ids: ["question", "options", "seconds", "start", "end", "error", "state", "title", "rows", "note"] });
  h2.byId.state.hidden = true;
  vm.runInContext(d.script, h2.ctx);
  assert.equal(h2.intervals.size, 0);
  h2.byId.start.onclick();
  assert.match(h2.byId.error.textContent, /two choices/);
  assert.equal(h2.byId.state.hidden, true);
  h2.emitTopic("poll.state", { question: "Q?", options: [{ text: "A", total: 1 }], votes: 1, endsAt: 999_000, over: true });
  assert.equal(h2.timers.size, 0, "dock stops ticking once poll is over");
});

test("wheel: skips chat announcement during Test and redraws slice updates after spin", () => {
  const { script } = readExample("wheel/files/index.html");
  const h = harness({
    ids: ["stage", "title", "wheel", "result"],
    settings: {
      spinSeconds: 2,
      announce: true,
      slices: [{ label: "A", weight: 1 }, { label: "B", weight: 1 }],
    },
  });
  vm.runInContext(script, h.ctx);

  // Spin during Test must not post to real chat.
  h.streamerz.testing = true;
  h.emitTopic("wheel.spin", "tester", false);
  h.streamerz.testing = false;

  // Update slices mid-spin: redraw is deferred until spin completes so slice.from/to are never undefined.
  h.emitSettings({ slices: [{ label: "Win $&", weight: 1 }, { label: "Gold", weight: 3 }] });
  h.advance(2500);
  h.runDueTimers();
  assert.equal(h.said.length, 0);

  // Next real spin uses redrawn slices without NaN rotation and announces safely.
  h.emitTopic("wheel.spin", "ana", false);
  for (const fn of h.rafs.values()) fn(h.ctx.performance.now());
  assert.equal(h.byId.wheel.style.transform.includes("NaN"), false);
  h.advance(2500);
  h.runDueTimers();
  assert.equal(h.said.length, 1);
});

test("scene-banner: rapid scene changes do not hide the newer scene", async () => {
  const { script } = readExample("scene-banner/files/index.html");
  const leaves = [];
  const h = harness({
    ids: ["banner"],
    settings: {
      seconds: 2,
      banners: [{ scene: "BRB", text: "Be right back" }, { scene: "Live", text: "Now live" }],
      enter: { name: "fade" },
      leave: { name: "fade" },
    },
  });
  h.byId.banner.hidden = true;
  h.streamerz.animate = (el, anim, opts) => {
    if (opts?.out) return new Promise(r => leaves.push(r));
    return Promise.resolve();
  };
  vm.runInContext(script, h.ctx);

  h.emitEvent("Obs.SceneChanged", { sceneName: "BRB" });
  assert.equal(h.byId.banner.hidden, false);
  assert.equal(h.byId.banner.textContent, "Be right back");

  // Auto-hide starts leaving, then a new scene arrives before leave completes.
  h.advance(2000);
  h.runDueTimers();
  assert.equal(leaves.length, 1);

  h.emitEvent("Obs.SceneChanged", { sceneName: "Live" });
  assert.equal(leaves.length, 2);
  // First leave resolves late: must NOT hide the banner.
  leaves[0]();
  await new Promise(r => setImmediate(r));
  // Second leave resolves: banner shows "Now live".
  leaves[1]();
  await new Promise(r => setImmediate(r));
  assert.equal(h.byId.banner.hidden, false);
  assert.equal(h.byId.banner.textContent, "Now live");
});

test("song-queue: switching topics does not register duplicate listeners", () => {
  const { script } = readExample("song-queue/files/index.html");
  const h = harness({
    ids: ["title", "rows", "empty"],
    settings: { topic: "q.a", rows: 5, title: "Queue", empty: "None" },
  });
  vm.runInContext(script, h.ctx);
  assert.equal(h.listeners.topics.get("q.a").length, 1);

  h.emitSettings({ topic: "q.b" });
  h.emitSettings({ topic: "q.a" });
  assert.equal(h.listeners.topics.get("q.a").length, 1);
  assert.equal(h.listeners.topics.get("q.b").length, 1);
});

test("sound-board player: cleans up playing Set when play rejects or errors", async () => {
  const { script } = readExample("sound-board/files/player.html");
  const h = harness({
    settings: { overlap: false, pads: [{ sound: "bad.wav", volume: 80 }] },
  });
  let failNext = true;
  const BaseAudio = h.MockAudio;
  h.ctx.Audio = class extends BaseAudio {
    play() {
      if (failNext) { failNext = false; return Promise.reject(new Error("blocked")); }
      return super.play();
    }
  };
  vm.runInContext(script, h.ctx);

  h.emitTopic("Demo.play", { pad: 0, at: 1 }, false);
  await new Promise(r => setImmediate(r));
  assert.equal(h.logged.length, 1);
  // A second play with overlap=false should not pause the already-removed failed audio.
  h.emitTopic("Demo.play", { pad: 0, at: 2 }, false);
  assert.equal(h.audios[0].paused, false);
});

test("tiktok-gifts: enforces minCoins on ongoing combos and supports coins fallback", () => {
  const { script } = readExample("tiktok-gifts/files/index.html");
  const h = harness({
    ids: ["list"],
    settings: { minCoins: 10, bigFrom: 50, most: 4, seconds: 5, text: "sent {gift}" },
  });
  vm.runInContext(script, h.ctx);

  // Ongoing combo below minCoins must not appear yet.
  h.emitEvent("TikTok.Gift", { user: "Ana", userId: "u1", giftId: 1, giftName: "Rose", diamondCount: 1, repeatCount: 3, repeatEnd: false });
  assert.equal(h.byId.list.children.length, 0);

  // Once total reaches minCoins, the pill appears with full count.
  h.emitEvent("TikTok.Gift", { user: "Ana", userId: "u1", giftId: 1, giftName: "Rose", diamondCount: 1, repeatCount: 10, repeatEnd: false });
  assert.equal(h.byId.list.children.length, 1);

  // Gift with coins only (no diamondCount) also passes.
  h.emitEvent("TikTok.Gift", { user: "Bo", userId: "u2", giftId: 2, giftName: "Star", coins: 20, repeatCount: 1, repeatEnd: true });
  assert.equal(h.byId.list.children.length, 2);
});

test("viewers: cancels overlapping rAF animations and guards null payload", () => {
  const { script } = readExample("viewers/files/index.html");
  const h = harness({ ids: ["row"], settings: { animationMs: 500, platforms: ["twitch"] } });
  vm.runInContext(script, h.ctx);

  h.emitTopic("viewers", { total: 10, twitch: 10, youtube: null, kick: null, tiktok: null });
  const firstCount = h.rafs.size;
  assert.equal(firstCount, 2); // total + twitch
  // Rapid second update cancels prior rAFs rather than doubling them.
  h.emitTopic("viewers", { total: 20, twitch: 20, youtube: null, kick: null, tiktok: null });
  assert.equal(h.rafs.size, 2);
  // Null payload does not throw.
  h.emitTopic("viewers", null);
});

test("control-dock, top-gifters, goal and credits handle edge inputs safely", async () => {
  // control-dock: overlapping loads keep only the latest response and clear stale error.
  const cd = readExample("control-dock/files/dock.html");
  const resolvers = [];
  const h1 = harness({
    ids: ["grid", "note", "reload"],
    actions: () => new Promise(r => resolvers.push(r)),
  });
  vm.runInContext(cd.script, h1.ctx);
  h1.byId.reload.onclick();
  resolvers[1]([{ id: "2", name: "New", enabled: true }]);
  await new Promise(r => setImmediate(r));
  resolvers[0]([{ id: "1", name: "Old", enabled: true }]);
  await new Promise(r => setImmediate(r));
  assert.equal(h1.byId.grid.children.length, 1);
  assert.equal(h1.byId.grid.children[0].textContent, "New");
  assert.equal(h1.byId.note.textContent, "");

  // top-gifters: numeric user names sort without throwing.
  const tg = readExample("top-gifters/files/index.html");
  const h2 = harness({ ids: ["title", "rows", "empty"], settings: { rows: 5, period: "1", title: "Top" } });
  vm.runInContext(tg.script, h2.ctx);
  h2.streamerz.testing = true;
  h2.emitTopic("gifters.preview", [{ user: 123, count: 5 }, { user: "Ana", count: 5 }]);
  assert.equal(h2.byId.rows.children.length, 2);

  // goal: TikTok coins falls back to diamondCount * repeatCount.
  const gl = readExample("goal/files/index.html");
  const h3 = harness({
    ids: ["goal", "title", "fill", "numbers", "reached"],
    settings: { counts: "TikTok coins", target: 100, current: 0, title: "{current}/{target}", platforms: ["tiktok"] },
  });
  vm.runInContext(gl.script, h3.ctx);
  h3.streamerz.testing = true;
  h3.emitAlert({ kind: "gift", platform: "tiktok", args: { diamondCount: 5, repeatCount: 4 } });
  assert.equal(h3.byId.title.textContent, "20/100");
});

test("alert-box: reads platform args for Kick cheers, Kick rewards, gift sub recipients, and Super Chat currency", () => {
  const { script } = readExample("alert-box/files/index.html");
  const h = harness({
    ids: ["stage", "extra"],
    settings: {
      platforms: ["twitch", "youtube", "kick", "tiktok"],
      rules: [
        { when: "Cheer", from: "Any", min: 100, max: 0, text: "%user% cheered %amount%", seconds: 2 },
        { when: "Reward", from: "Any", min: 0, max: 0, text: "%user% redeemed %gift%", seconds: 2 },
        { when: "Gift sub", from: "Any", min: 0, max: 0, text: "%user% gifted a sub to %gift%", seconds: 2 },
        { when: "Super Chat", from: "Any", min: 5, max: 0, text: "%user% sent %amount%", seconds: 2 },
      ],
    },
  });
  vm.runInContext(script, h.ctx);
  const { amount, words, pick } = h.window.alertBox;

  // Kick cheer with kicks.amount (no bits).
  const kickCheer = { kind: "cheer", platform: "kick", user: "duda", args: { "kicks.amount": 250, amount: 250 } };
  assert.equal(amount(kickCheer), 250);
  assert.equal(words(kickCheer).amount, "250");
  assert.ok(pick(kickCheer), "Kick cheer above min matches rule");

  const kickCheerOnlyDot = { kind: "cheer", platform: "kick", user: "duda", args: { "kicks.amount": 150 } };
  assert.equal(amount(kickCheerOnlyDot), 150);
  assert.equal(words(kickCheerOnlyDot).amount, "150");

  // Kick reward title.
  const kickReward = { kind: "reward", platform: "kick", user: "duda", args: { "reward.title": "Hydrate" } };
  assert.equal(words(kickReward).gift, "Hydrate");

  // Twitch and Kick gift sub recipients.
  const twitchGift = { kind: "giftsub", platform: "twitch", user: "Ana", args: { recipientUser: "Bob", recipientUserName: "bob" } };
  assert.equal(words(twitchGift).gift, "Bob");
  const kickGift = { kind: "giftsub", platform: "kick", user: "duda", args: { "recipient.userName": "kai_k" } };
  assert.equal(words(kickGift).gift, "kai_k");

  // YouTube Super Chat from Test sample (currency string only, no microAmount).
  const testSuper = { kind: "superchat", platform: "youtube", user: "Leo", args: { amount: "$10.00" } };
  assert.equal(amount(testSuper), 10);
  assert.equal(words(testSuper).amount, "$10.00");
  assert.ok(pick(testSuper), "Test Super Chat above min matches rule");

  // Live YouTube Super Chat keeps currency text while comparing numeric microAmount.
  const liveSuper = { kind: "superchat", platform: "youtube", user: "Leo", args: { amount: "€2.50", microAmount: 2_500_000, currencyCode: "EUR" } };
  assert.equal(amount(liveSuper), 2.5);
  assert.equal(words(liveSuper).amount, "€2.50");

  // Template test sample with amountString keeps currency text.
  const tplSuper = { kind: "superchat", platform: "youtube", user: "Bea", args: { amount: 20, amountString: "$20.00" } };
  assert.equal(amount(tplSuper), 20);
  assert.equal(words(tplSuper).amount, "$20.00");
});

test("alert-box: mute state survives settings replacement", () => {
  const { script } = readExample("alert-box/files/index.html");
  const baseSettings = {
    platforms: ["twitch"],
    mode: "One at a time",
    animOut: "None",
    scale: 100,
    rules: [{ when: "Follow", from: "Any", text: "%user% followed", sound: "chime.wav", seconds: 2 }],
  };
  const h = harness({ ids: ["stage", "extra"], settings: baseSettings });
  vm.runInContext(script, h.ctx);

  h.window.alertBox.control({ do: "mute" });
  assert.equal(h.window.alertBox.state().muted, true);

  // Client replaces all keys on streamerz.settings when Settings arrives.
  h.replaceSettings({ ...baseSettings, scale: 125 });
  assert.equal(h.window.alertBox.state().muted, true);

  h.emitAlert({ kind: "follow", platform: "twitch", user: "Ana", args: {} });
  assert.equal(h.audios[0].muted, true);
});

test("goal: counts Kick and YouTube gift bombs by count and preserves counts across racing Settings echoes", async () => {
  const { script } = readExample("goal/files/index.html");
  const resolvers = [];
  const h = harness({
    ids: ["goal", "title", "fill", "numbers", "reached"],
    settings: { counts: "Subs and members", target: 100, current: 0, title: "{current}/{target}", platforms: ["twitch", "kick", "youtube"] },
    set: () => new Promise(r => resolvers.push(r)),
  });
  vm.runInContext(script, h.ctx);

  // Kick mass gift (35017) and YouTube membership gift (4014) use args.count.
  h.emitAlert({ kind: "giftbomb", platform: "kick", args: { count: 10 } });
  assert.equal(h.byId.title.textContent, "10/100");
  assert.equal(h.sets.length, 1);
  assert.equal(h.sets[0].value, 10);

  // Second alert arrives while first set is in flight.
  h.emitAlert({ kind: "giftbomb", platform: "youtube", args: { count: 5 } });
  assert.equal(h.byId.title.textContent, "15/100");
  assert.equal(h.sets.length, 1, "writes are serialized");

  // Settings echo for the first write arrives: must NOT revert 15 back to 10.
  h.emitSettings({ current: 10 });
  assert.equal(h.byId.title.textContent, "15/100");

  // Unrelated settings change before second write lands must NOT revert 15 either.
  h.emitSettings({ barColor: "#22c55e" });
  assert.equal(h.byId.title.textContent, "15/100");

  // First write finishes -> second write (15) starts.
  resolvers[0]();
  await new Promise(r => setImmediate(r));
  assert.equal(h.sets.length, 2);
  assert.equal(h.sets[1].value, 15);

  resolvers[1]();
  await new Promise(r => setImmediate(r));
  h.emitSettings({ current: 15 });
  assert.equal(h.byId.title.textContent, "15/100");

  // Delayed Settings echo arriving after immediate-resolving writes must not clobber later count.
  const h2 = harness({
    ids: ["goal", "title", "fill", "numbers", "reached"],
    settings: { counts: "Follows", target: 10, current: 0, title: "{current}/{target}", platforms: ["twitch"] },
  });
  vm.runInContext(script, h2.ctx);
  h2.emitAlert({ kind: "follow", platform: "twitch", args: {} });
  await new Promise(r => setImmediate(r));
  h2.emitAlert({ kind: "follow", platform: "twitch", args: {} });
  await new Promise(r => setImmediate(r));
  h2.emitSettings({ current: 1 });
  assert.equal(h2.byId.title.textContent, "2/10");
  h2.emitSettings({ current: 2 });
  assert.equal(h2.byId.title.textContent, "2/10");

  // Manual reset in Settings after echoes settled updates current to 0.
  h2.emitSettings({ current: 0 });
  assert.equal(h2.byId.title.textContent, "0/10");
});

test("scene-banner: allows seconds=0 in template and keeps banner until next scene", async () => {
  const tpl = JSON.parse(readFileSync(new URL("../assets/examples/scene-banner/template.json", import.meta.url), "utf8"));
  const secondsVar = tpl.meta.variables.find(v => v.name === "seconds");
  assert.equal(secondsVar.min, 0);

  const { script } = readExample("scene-banner/files/index.html");
  const h = harness({
    ids: ["banner"],
    settings: { seconds: 0, banners: [{ scene: "BRB", text: "Be right back" }] },
  });
  h.byId.banner.hidden = true;
  vm.runInContext(script, h.ctx);

  h.emitEvent("Obs.SceneChanged", { sceneName: "BRB" });
  await new Promise(r => setImmediate(r));
  assert.equal(h.byId.banner.hidden, false);
  assert.equal(h.timers.size, 0, "seconds=0 schedules no hide timer");
  h.advance(60_000);
  h.runDueTimers();
  assert.equal(h.byId.banner.hidden, false);

  h.emitEvent("Obs.SceneChanged", { sceneName: "Gameplay" });
  await new Promise(r => setImmediate(r));
  assert.equal(h.byId.banner.hidden, true);
});

test("control-dock: uses in-page two-click confirm instead of window.confirm", async () => {
  const { script } = readExample("control-dock/files/dock.html");
  const h = harness({
    ids: ["grid", "note", "reload"],
    settings: { confirm: true, columns: 2 },
    actions: () => Promise.resolve([
      { id: "a", name: "Alpha", enabled: true },
      { id: "b", name: "Beta", enabled: true },
    ]),
  });
  h.ctx.confirm = () => { throw new Error("window.confirm is blocked in OBS docks"); };
  h.window.confirm = h.ctx.confirm;
  vm.runInContext(script, h.ctx);
  await new Promise(r => setImmediate(r));

  const [btnA, btnB] = h.byId.grid.children;
  // First click arms Alpha without running it or calling window.confirm.
  await btnA.onclick();
  assert.equal(h.ran.length, 0);
  assert.equal(btnA.classList.contains("armed"), true);
  assert.equal(btnA.textContent, "Run Alpha?");

  // Clicking Beta disarms Alpha and arms Beta.
  await btnB.onclick();
  assert.equal(h.ran.length, 0);
  assert.equal(btnA.classList.contains("armed"), false);
  assert.equal(btnA.textContent, "Alpha");
  assert.equal(btnB.classList.contains("armed"), true);

  // Second click on Beta runs it and disarms.
  await btnB.onclick();
  assert.equal(h.ran.length, 1);
  assert.equal(h.ran[0].action, "b");
  assert.equal(btnB.classList.contains("armed"), false);
  assert.equal(btnB.textContent, "Beta");

  // Auto-disarms after timeout.
  await btnA.onclick();
  assert.equal(btnA.classList.contains("armed"), true);
  h.advance(4000);
  h.runDueTimers();
  assert.equal(btnA.classList.contains("armed"), false);
  assert.equal(btnA.textContent, "Alpha");
});

test("poll, wheel and goal: skip live side effects in preview mode", () => {
  // Poll in preview skips start and result chat announcements.
  const p = readExample("poll/files/index.html");
  const hp = harness({
    ids: ["stage", "poll", "clock", "question", "choices", "how"],
    settings: { seconds: 10, announce: true },
    preview: true,
  });
  vm.runInContext(p.script, hp.ctx);
  hp.emitTopic("poll.start", "Q? | One | Two", false);
  hp.emitChat({ platform: "twitch", user: "ana", userId: "1", text: "1" });
  hp.emitTopic("poll.end", 1, false);
  assert.equal(hp.said.length, 0);

  // Wheel in preview skips chat announcement.
  const w = readExample("wheel/files/index.html");
  const hw = harness({
    ids: ["stage", "title", "wheel", "result"],
    settings: { spinSeconds: 2, announce: true, slices: [{ label: "A", weight: 1 }, { label: "B", weight: 1 }] },
    preview: true,
  });
  vm.runInContext(w.script, hw.ctx);
  hw.emitTopic("wheel.spin", "ana", false);
  hw.advance(2500);
  hw.runDueTimers();
  assert.equal(hw.said.length, 0);

  // Goal in preview updates bar visually without calling streamerz.set.
  const g = readExample("goal/files/index.html");
  const hg = harness({
    ids: ["goal", "title", "fill", "numbers", "reached"],
    settings: { counts: "Follows", target: 10, current: 0, title: "{current}/{target}", platforms: ["twitch"] },
    preview: true,
  });
  vm.runInContext(g.script, hg.ctx);
  hg.emitAlert({ kind: "follow", platform: "twitch", args: {} });
  assert.equal(hg.byId.title.textContent, "1/10");
  assert.equal(hg.sets.length, 0);
});

test("chat-aloud: drops moderated queued lines, stops moderated playing line, and applies volume and caption live", async () => {
  const { script } = readExample("chat-aloud/files/index.html");
  const pending = [];
  const h = harness({
    ids: ["caption"],
    settings: { platforms: ["twitch", "kick"], volume: 100, caption: true },
    speak: text => new Promise(resolve => {
      const audio = new h.MockAudio("/speech/" + pending.length);
      pending.push({ text, audio, resolve: () => resolve(audio) });
    }),
  });
  vm.runInContext(script, h.ctx);

  // Queue 4 messages: m1 starts synthesizing; m2 (deleted by msgId) and m3 (user banned) wait; m4 stays.
  h.emitChat({ platform: "twitch", user: "ana", userId: "u1", msgId: "m1", text: "one" });
  h.emitChat({ platform: "twitch", user: "bob", userId: "u2", msgId: "m2", text: "two" });
  h.emitChat({ platform: "twitch", user: "cy", userId: "u3", msgId: "m3", text: "three" });
  h.emitChat({ platform: "kick", user: "dee", userId: "u3", msgId: "m2", text: "four" });
  assert.equal(pending.length, 1);

  // Delete m2 and ban u3 on twitch: kick's m2/u3 must stay unaffected.
  h.emitRemoved({ platform: "twitch", msgId: "m2", userId: "" });
  h.emitRemoved({ platform: "twitch", msgId: "", userId: "u3" });

  // Resolve m1 and let it start playing; verify live volume and caption toggles.
  pending[0].resolve();
  await new Promise(r => setImmediate(r));
  assert.equal(pending[0].audio.volume, 1);
  assert.equal(h.byId.caption.hidden, false);

  h.emitSettings({ volume: 30, caption: false });
  assert.equal(pending[0].audio.volume, 0.3);
  assert.equal(h.byId.caption.hidden, true);
  h.emitSettings({ caption: true });
  assert.equal(h.byId.caption.hidden, false);

  // Moderate m1 while playing: pauses audio, hides caption, skips m2 & m3, speaks kick's "four".
  h.emitRemoved({ platform: "twitch", msgId: "m1", userId: "" });
  await new Promise(r => setImmediate(r));
  assert.equal(pending[0].audio.paused, true);
  assert.equal(h.byId.caption.hidden, true);
  assert.equal(pending.length, 2);
  assert.equal(pending[1].text, "four");

  // Delete "four" while it is still synthesizing: resolved audio must not play.
  h.emitRemoved({ platform: "kick", msgId: "m2", userId: "" });
  pending[1].resolve();
  await new Promise(r => setImmediate(r));
  assert.equal(pending[1].audio.played, undefined);
});

test("chat, chat-dock and danmaku: skip deleted history, filter showEvents kinds, and apply settings live", () => {
  // Chat overlay: deleted history omitted, showEvents filters kinds, settings update existing lines.
  const chatEx = readExample("chat/files/index.html");
  const hc = harness({
    ids: ["chat"],
    settings: { platforms: ["twitch", "kick"], showPlatform: true, showBadges: true, showAvatars: false, showTime: false, showEvents: true, hideCommands: false },
  });
  vm.runInContext(chatEx.script, hc.ctx);

  hc.emitChat({ platform: "twitch", user: "ana", userId: "1", msgId: "d1", text: "gone", deleted: true });
  assert.equal(hc.byId.chat.children.length, 0, "deleted history line is omitted");

  hc.emitChat({ platform: "twitch", user: "ana", userId: "1", msgId: "m1", text: "hello" });
  hc.emitChat({ platform: "kick", user: "bot", userId: "2", msgId: "m2", text: "!help" });
  hc.emitAlert({ kind: "follow", platform: "twitch", user: "f", event: "followed" });
  hc.emitAlert({ kind: "timeout", platform: "twitch", user: "t", event: "timed out" });
  hc.emitAlert({ kind: "ban", platform: "twitch", user: "b", event: "banned" });
  hc.emitAlert({ kind: "gift", platform: "tiktok", user: "tt", event: "Rose", args: { giftType: 1, repeatEnd: false } });
  hc.emitAlert({ kind: "sub", platform: "twitch", user: "subber", event: "subscribed" });
  assert.equal(hc.byId.chat.children.length, 3, "only chat lines and allowed event kinds appear");

  // Toggle display and filter settings live on already-rendered lines.
  hc.emitSettings({ showTime: true, showBadges: false, showPlatform: false, showAvatars: true, hideCommands: true, showEvents: false });
  assert.equal(hc.byId.chat.children.length, 1);
  assert.equal(hc.byId.chat.children[0]._options.time, true);
  assert.equal(hc.byId.chat.children[0]._options.badges, false);
  assert.equal(hc.byId.chat.children[0]._options.platform, false);
  assert.equal(hc.byId.chat.children[0]._options.avatar, true);

  // Turning showEvents back on restores the sub event; adding ana to ignore hides her line.
  hc.emitSettings({ showEvents: true, ignore: "ana" });
  assert.equal(hc.byId.chat.children.length, 1);
  assert.match(hc.byId.chat.children[0].textContent, /^subber:/);

  // Chat dock: filters showEvents kinds and re-renders existing lines while keeping deleted class.
  const dockEx = readExample("chat-dock/files/index.html");
  const hd = harness({
    ids: ["chat", "bar", "where", "text", "note"],
    settings: { showTime: true, showBadges: true, showAvatars: false, showEvents: true },
  });
  vm.runInContext(dockEx.script, hd.ctx);
  hd.emitChat({ platform: "twitch", user: "ana", userId: "1", msgId: "m1", text: "hi" });
  hd.emitRemoved({ platform: "twitch", msgId: "m1", userId: "" });
  hd.emitAlert({ kind: "follow", platform: "twitch", user: "f", event: "followed" });
  hd.emitAlert({ kind: "raid", platform: "twitch", user: "r", event: "raided" });
  assert.equal(hd.byId.chat.children.length, 2);
  hd.emitSettings({ showTime: false, showAvatars: true, showEvents: false });
  assert.equal(hd.byId.chat.children.length, 1);
  assert.equal(hd.byId.chat.children[0].classList.contains("deleted"), true);
  assert.equal(hd.byId.chat.children[0]._options.time, false);
  assert.equal(hd.byId.chat.children[0]._options.avatar, true);

  // Flying chat (danmaku): skips deleted lines and non-sub/gift/raid alerts.
  const danEx = readExample("danmaku/files/index.html");
  const hdan = harness({ ids: ["sky"], settings: { platforms: ["twitch"], showEvents: true, speed: 5, most: 10 } });
  vm.runInContext(danEx.script, hdan.ctx);
  hdan.emitChat({ platform: "twitch", user: "ana", userId: "1", msgId: "1", text: "gone", deleted: true });
  hdan.emitAlert({ kind: "follow", platform: "twitch", user: "f", event: "followed" });
  hdan.emitAlert({ kind: "ban", platform: "twitch", user: "b", event: "banned" });
  hdan.emitAlert({ kind: "raid", platform: "twitch", user: "r", event: "raided" });
  assert.equal(hdan.byId.sky.children.length, 1);
});

test("now-playing, poll and countdown-to: live marquee, live howTo, and persisted addMinute", async () => {
  // Now playing: recomputes marquee --over and .long when settings change.
  const np = readExample("now-playing/files/index.html");
  const hnp = harness({
    ids: ["stage", "card", "back", "cover", "words", "label", "title", "artist", "album", "progress", "now", "track", "bar", "end"],
    settings: { hideWhenPaused: false, showFor: 0, scale: 100 },
  });
  hnp.byId.back.append(makeEl("i"), makeEl("i"));
  for (const id of ["title", "artist", "album"]) {
    hnp.byId[id].clientWidth = 200;
    const span = makeEl("span");
    span.offsetWidth = 180;
    hnp.byId[id].append(span);
  }
  vm.runInContext(np.script, hnp.ctx);

  hnp.emitTopic("song", { title: "A Long Song Title", artist: "Artist", playing: true, durationMs: 60000, positionMs: 0, at: 1_000_000 });
  assert.equal(hnp.byId.title.classList.contains("long"), false);

  // Larger scale makes the span overflow the line width: Settings must recompute marquee.
  hnp.byId.title.firstElementChild.offsetWidth = 320;
  hnp.emitSettings({ scale: 160 });
  assert.equal(hnp.byId.title.classList.contains("long"), true);
  assert.equal(hnp.byId.title.style.getPropertyValue("--over"), "-120px");

  // Poll: live howTo updates on active poll without overwriting ended poll.
  const pollEx = readExample("poll/files/index.html");
  const hp = harness({
    ids: ["stage", "poll", "clock", "question", "choices", "how"],
    settings: { seconds: 30, announce: false, howTo: "Type 1 or 2" },
  });
  vm.runInContext(pollEx.script, hp.ctx);
  hp.emitTopic("poll.start", "Game? | A | B", false);
  assert.equal(hp.byId.how.textContent, "Type 1 or 2");
  hp.emitSettings({ howTo: "Reply with the choice number" });
  assert.equal(hp.byId.how.textContent, "Reply with the choice number");
  hp.emitTopic("poll.end", 1, false);
  hp.emitSettings({ howTo: "Should stay hidden when over" });
  assert.equal(hp.byId.how.textContent, "");

  // Countdown to: addMinute persists target via streamerz.set and handles racing echoes.
  const ct = readExample("countdown-to/files/index.html");
  const resolvers = [];
  const hct = harness({
    ids: ["card", "title", "time"],
    settings: { target: 1_000_000 + 60_000, done: "Go!", title: "Soon" },
    set: () => new Promise(r => resolvers.push(r)),
  });
  vm.runInContext(ct.script, hct.ctx);
  hct.emitControl("addMinute", 1_000_001, 0);
  assert.equal(hct.sets.length, 1);
  assert.equal(hct.sets[0].name, "target");
  assert.equal(hct.sets[0].value, 1_000_000 + 120_000);
  hct.emitControl("addMinute", 1_000_002, 1_000_001);
  hct.emitSettings({ target: 1_000_000 + 120_000 }); // delayed echo from first add
  assert.equal(hct.byId.time.textContent, "3:00");
  resolvers[0]();
  await new Promise(r => setImmediate(r));
  assert.equal(hct.sets.length, 2);
  assert.equal(hct.sets[1].value, 1_000_000 + 180_000);

  // Countdown to in preview skips streamerz.set.
  const hctPreview = harness({
    ids: ["card", "title", "time"],
    settings: { target: 1_000_000 + 60_000, done: "Go!", title: "Soon" },
    preview: true,
  });
  vm.runInContext(ct.script, hctPreview.ctx);
  hctPreview.emitControl("addMinute", 1_000_001, 0);
  assert.equal(hctPreview.byId.time.textContent, "2:00");
  assert.equal(hctPreview.sets.length, 0);
});

test("chat, chat-dock, danmaku, emote wall and chat-aloud: a /clear takes that platform's lines only", async () => {
  const clear = { platform: "twitch", msgId: "", userId: "" };
  const twitch = { platform: "twitch", user: "ana", userId: "1", msgId: "t1", text: "hi", parts: [{ e: "Kappa", u: "https://e/1.png" }] };
  const kick = { platform: "kick", user: "bo", userId: "2", msgId: "k1", text: "yo", parts: [{ e: "KEK", u: "https://e/2.png" }] };

  const hc = harness({ ids: ["chat"], settings: { showEvents: true } });
  vm.runInContext(readExample("chat/files/index.html").script, hc.ctx);
  hc.emitChat(twitch);
  hc.emitAlert({ kind: "sub", platform: "twitch", user: "s", userId: "3", event: "subscribed" });
  hc.emitChat(kick);
  hc.emitRemoved(clear);
  assert.deepEqual(hc.byId.chat.children.map(e => e.dataset.user), ["kick:2"]);

  const hd = harness({ ids: ["chat", "bar", "where", "text", "note"], settings: {} });
  vm.runInContext(readExample("chat-dock/files/index.html").script, hd.ctx);
  hd.emitChat(twitch);
  hd.emitChat(kick);
  hd.emitRemoved(clear);
  assert.deepEqual(hd.byId.chat.children.map(e => e.classList.contains("deleted")), [true, false]);

  const hs = harness({ ids: ["sky"], settings: { speed: 5, most: 10 } });
  vm.runInContext(readExample("danmaku/files/index.html").script, hs.ctx);
  hs.emitChat(twitch);
  hs.emitChat(kick);
  hs.emitRemoved(clear);
  assert.deepEqual(hs.byId.sky.children.map(e => e.dataset.user), ["kick:2"]);

  const hw = harness({ ids: ["wall"], settings: { seconds: 3, most: 10 } });
  vm.runInContext(readExample("emote-wall/files/index.html").script, hw.ctx);
  hw.emitChat(twitch);
  hw.emitChat(kick);
  hw.emitRemoved(clear);
  assert.deepEqual(hw.byId.wall.children.map(e => e.dataset.user), ["kick:2"]);

  // Chat aloud: the Twitch line being read stops, the waiting Twitch line goes, Kick's is read next.
  const pending = [];
  const ha = harness({
    ids: ["caption"],
    settings: { volume: 100, caption: true },
    speak: text => new Promise(resolve => {
      const audio = new ha.MockAudio("/speech/" + pending.length);
      pending.push({ text, audio, resolve: () => resolve(audio) });
    }),
  });
  vm.runInContext(readExample("chat-aloud/files/index.html").script, ha.ctx);
  ha.emitChat(twitch);
  ha.emitChat({ ...twitch, msgId: "t2", text: "again" });
  ha.emitChat(kick);
  pending[0].resolve();
  await new Promise(r => setImmediate(r));
  ha.emitRemoved(clear);
  await new Promise(r => setImmediate(r));
  assert.equal(pending[0].audio.paused, true);
  assert.deepEqual(pending.map(p => p.text).slice(1), ["yo"]);
});

test("goal, alerts and alert-box: a TikTok combo counts and shows once", () => {
  const tick = (repeatCount, repeatEnd, extra = {}) => ({
    kind: "gift", platform: "tiktok", user: "Dee", userId: "d1", event: "sent Rose",
    args: { giftId: 5655, giftName: "Rose", giftType: 1, diamondCount: 1, repeatCount, repeatEnd, ...extra },
  });

  // Goal bar: ticks add nothing, the last one adds the whole combo; a gift that is no combo counts at once.
  const hg = harness({
    ids: ["goal", "title", "fill", "numbers", "reached"],
    settings: { counts: "TikTok coins", target: 1000, current: 0, title: "{current}/{target}", platforms: ["tiktok"] },
  });
  vm.runInContext(readExample("goal/files/index.html").script, hg.ctx);
  hg.emitAlert(tick(1, false));
  hg.emitAlert(tick(3, false));
  assert.equal(hg.byId.title.textContent, "0/1000");
  hg.emitAlert(tick(5, true, { coins: 5 }));
  hg.emitAlert({ kind: "gift", platform: "tiktok", userId: "e", args: { giftType: 0, diamondCount: 100, repeatCount: 1, repeatEnd: false } });
  assert.equal(hg.byId.title.textContent, "105/1000");

  // Alerts: one card, for the last tick.
  const hl = harness({ ids: ["list"], settings: {} });
  vm.runInContext(readExample("alerts/files/index.html").script, hl.ctx);
  hl.emitAlert(tick(1, false));
  hl.emitAlert(tick(3, false));
  assert.equal(hl.byId.list.children.length, 0);
  hl.emitAlert(tick(5, true));
  assert.equal(hl.byId.list.children.length, 1);

  // Alert box with combos: the combo grows on its one alert, and is not shown again once that left.
  const rules = [{ when: "TikTok gift", from: "Any", text: "%user% %amount%", seconds: 2 }];
  const hb = harness({ ids: ["stage", "extra"], settings: { mode: "One at a time", animOut: "None", rules } });
  vm.runInContext(readExample("alert-box/files/index.html").script, hb.ctx);
  const box = hb.window.alertBox;
  hb.emitAlert(tick(1, false));
  hb.emitAlert(tick(2, false));
  assert.equal(box.showing.length, 1);
  assert.equal(box.waiting.length, 0);
  assert.equal(box.showing[0].el.querySelector(".count").textContent, "x2");
  box.control({ do: "skip" });
  assert.equal(box.showing.length, 0);
  hb.emitAlert(tick(4, false));
  hb.emitAlert(tick(5, true));
  assert.equal(box.showing.length + box.waiting.length, 0);
  // Replay shows the whole combo; a new combo of the same gift is a new alert.
  assert.equal(box.last[0].a.args.repeatCount, 5);
  assert.equal(box.last.length, 1);
  hb.emitAlert(tick(1, false));
  assert.equal(box.showing.length, 1);

  // Alert box without combos: only the last tick shows.
  const ho = harness({ ids: ["stage", "extra"], settings: { mode: "One at a time", animOut: "None", combos: false, rules } });
  vm.runInContext(readExample("alert-box/files/index.html").script, ho.ctx);
  ho.emitAlert(tick(1, false));
  ho.emitAlert(tick(3, false));
  assert.equal(ho.window.alertBox.showing.length, 0);
  ho.emitAlert(tick(5, true));
  assert.equal(ho.window.alertBox.showing.length, 1);
  assert.equal(ho.window.alertBox.showing[0].el.querySelector(".count").textContent, "x5");
});

function studio(file, search = "", group = "Studio layers") {
  const read = name => readFileSync(new URL("../assets/examples/studio/files/" + name, import.meta.url), "utf8");
  const html = read(file);
  const h = harness();
  const main = makeEl("main");
  main.classList.add(html.match(/<main class="(\w+)"/)[1]);
  for (const tag of ["aside", "section", "strong", "span", "small", "b"]) {
    if (!html.includes("<" + tag + ">") && !html.includes("<" + tag + " ")) continue;
    const node = makeEl(tag);
    if (tag === "section") node.hidden = true;
    Object.defineProperty(node, "childElementCount", { get: () => node.children.length });
    main.append(node);
  }
  h.streamerz.group = group;
  h.document.querySelector = () => main;
  h.ctx.location.search = search;
  h.ctx.URLSearchParams = URLSearchParams;
  h.ctx.requestAnimationFrame = fn => fn();
  vm.runInContext(read("studio.js"), h.ctx);
  return { ...h, main, chat: main.querySelector("aside"), card: main.querySelector("section") };
}

test("Studio frames keep samples out of live chat and play alerts in order", () => {
  for (const group of ["Studio Rift", "Studio Overworld"]) {
    const h = studio("index.html", "", group);
    const { chat, card, main } = h;
    assert.equal(main.classList.contains("world"), group === "Studio Overworld");
    h.emitTopic("studio.sample", "raid");
    assert.equal(chat.children.length, 0);
    assert.equal(card.hidden, true);
    h.emitChat({ user: "Alex", platform: "kick", msgId: "1", text: "<b>safe</b>" });
    assert.equal(chat.firstChild.children[1], "<b>safe</b>");
    h.emitRemoved({ platform: "kick", msgId: "1" });
    assert.equal(chat.children.length, 0);
    h.streamerz.testing = true;
    h.emitTopic("studio.sample", "raid");
    h.streamerz.testing = false;
    assert.deepEqual(chat.children.map(row => row.firstChild.textContent), ["mossy_toad", "kiwi.exe", "soupdragon"]);
    for (const row of [...chat.children]) row.dispatch("animationend", { animationName: "dismiss" });
    assert.equal(chat.children.length, 0);
    const kinds = ["follow", "sub", "gift", "cheer", "donation"];
    for (const kind of kinds) h.emitAlert({ kind, user: kind });
    for (const [name, item] of [["pixelpaula", "sword"], ["follow", "flower"], ["sub", "gem"], ["gift", "cake"], ["cheer", "coin"], ["donation", "coin"]]) {
      assert.equal(card.dataset.item, item);
      assert.equal(main.querySelector("b").textContent, name);
      card.dispatch("animationend", { animationName: "signal" });
    }
    assert.equal(card.hidden, true);
  }
});

test("Studio sources subscribe independently and expose bounded queues and live controls", () => {
  const chat = studio("chat.html");
  const alerts = studio("alerts.html");
  const frame = studio("frame.html");
  assert.deepEqual([chat, alerts, frame].map(h => [h.listeners.chat.length, h.listeners.alerts.length]), [[1, 0], [0, 1], [0, 0]]);
  assert.equal(frame.listeners.topics.size, 0);
  for (let i = 0; i < 40; i++) {
    chat.emitChat({ text: "Message " + i });
    alerts.emitAlert({ kind: "raid", user: "User " + i });
  }
  assert.equal(chat.chat.children.length, 3);
  assert.equal(chat.chat.firstChild.children[1], "Message 37");
  chat.emitControl("clearChat", 1);
  assert.equal(chat.chat.children.length, 0);
  for (let i = 0; i <= 12; i++) {
    assert.equal(alerts.main.querySelector("b").textContent, "User " + i);
    alerts.emitControl("skipAlert", i);
  }
  assert.equal(alerts.card.hidden, true);
});

test("Studio style and camera placement follow Settings unless pinned by the source URL", () => {
  const h = studio("frame.html", "?style=unrecognized");
  h.emitSettings({ style: "Minecraft", channel: "<b>safe</b>", plate: "Bottom" });
  assert.equal(h.main.querySelector("strong").textContent, "<b>safe</b>");
  assert.ok(h.main.classList.contains("world"));
  assert.ok(h.main.classList.contains("bottom"));
  h.emitSettings({ style: "League", plate: "Top" });
  assert.ok(!h.main.classList.contains("world"));
  assert.ok(!h.main.classList.contains("bottom"));
  for (const style of ["Minecraft", "overworld", "League", "RIFT"]) {
    const world = ["Minecraft", "overworld"].includes(style);
    const frame = studio("frame.html", "?streamerz=mark&style=" + style + "&plate=bottom");
    frame.emitSettings({ style: world ? "League" : "Minecraft", plate: "Top" });
    assert.equal(frame.main.classList.contains("world"), world);
    assert.ok(frame.main.classList.contains("bottom"));
  }
});

const examples = new URL("../assets/examples/", import.meta.url);
const themes = readdirSync(examples).filter(name => name.startsWith("theme-"));
// A set draws with the shared kit; the three older themes have their pages in their own theme.js.
const isSet = theme => /(?<![.\w])set\(/.test(readFileSync(new URL(theme + "/files/theme.js", examples), "utf8"));
for (const theme of themes) {
  const read = file => readFileSync(new URL(theme + "/" + file, examples), "utf8");
  const { meta } = JSON.parse(read("template.json"));

  test(theme + ": each scene uses full-size pages and ends with alerts", () => {
    const { scenes } = JSON.parse(isSet(theme) ? readFileSync(new URL("kit/scenes.json", examples), "utf8") : read("files/scenes.json"));
    assert.equal(scenes.length, 6);
    for (const scene of scenes) {
      for (const [layers, camera, suffix, width, height] of [
        ["layers", "camera", "", 1920, 1080], ["vertical", "verticalCamera", "-vertical", 1080, 1920],
      ]) {
        assert.equal(scene[layers].at(-1), "alerts" + suffix + ".html");
        for (const file of scene[layers]) {
          if (file === "@camera") {
            const { x, y, w, h } = scene[camera];
            assert.ok(x >= 0 && y >= 0 && w > 0 && h > 0 && x + w <= width && y + h <= height);
          } else {
            const page = meta.template.pages.find(p => p.file === file);
            assert.deepEqual([page.width, page.height], [width, height]);
          }
        }
      }
    }
  });

  test(theme + ": follows My look and uses only fonts that come with Streamerz", () => {
    const looks = Object.fromEntries(meta.variables.filter(v => v.look).map(v => [v.look, v.name]));
    assert.ok(looks.name && looks.socials && looks.main);
    const css = read("files/theme.css");
    const fonts = [...css.matchAll(/"([A-Z][A-Za-z0-9 ]+)"/g)].map(m => m[1])
      .concat(meta.variables.filter(v => v.widget?.kind === "font" || v.kind === "font").map(v => v.default));
    const files = readdirSync(new URL("../assets/overlays/fonts/", import.meta.url));
    const ours = fonts.filter(font => files.some(file => file.startsWith(font.toLowerCase().replaceAll(" ", "-"))));
    assert.ok(ours.length > 0, theme + " names no font of the library: " + fonts);
  });
}

for (const theme of themes.filter(theme => !isSet(theme))) {
  const read = file => readFileSync(new URL(theme + "/" + file, examples), "utf8");
  const { meta } = JSON.parse(read("template.json"));
  const settings = Object.fromEntries(meta.variables.map(v => [v.name, v.default]));
  function open(page) {
    const h = harness({ settings });
    h.document.body.dataset = { page, canvas: "horizontal" };
    h.document.addEventListener = () => {};
    h.ctx.addEventListener = h.document.body.addEventListener;
    vm.runInContext(read("files/theme.js"), h.ctx);
    return h;
  }

  test(theme + ": the countdown finishes and restarts on activation", () => {
    const h = open("starting");
    const body = h.document.body;
    assert.equal(body.querySelector("p").textContent, "05:00");
    h.advance(300000);
    h.runDueTimers();
    assert.equal(body.querySelector("em").textContent, "now");
    body.dispatch("obsSourceActiveChanged", { detail: { active: true } });
    assert.equal(body.querySelector("p").textContent, "05:00");
  });

  test(theme + ": queue alerts, save Twitch and Kick names and leave tests out", () => {
    const h = open("alerts");
    h.streamerz.testing = true;
    h.emitAlert({ platform: "kick", kind: "follow", user: "Test" });
    h.streamerz.testing = false;
    h.emitAlert({ platform: "youtube", kind: "superchat", user: "Extra" });
    assert.deepEqual(h.sets, []);
    const body = h.document.body;
    assert.equal(body.querySelector("b").textContent, "Test");
    body.querySelector("aside").dispatch("animationend");
    assert.equal(body.querySelector("b").textContent, "Extra");
    for (const [platform, kind, name] of [
      ["twitch", "follow", "latestFollower"], ["kick", "giftbomb", "latestSubscriber"],
      ["kick", "cheer", "latestCheerer"], ["twitch", "donation", "latestDonator"],
    ]) {
      h.emitAlert({ platform, kind, user: kind });
      assert.deepEqual(h.sets.at(-1), { name, value: kind });
    }
    const labels = open("labels");
    labels.emitSettings(Object.fromEntries(h.sets.map(({ name, value }) => [name, value])));
    assert.deepEqual(labels.document.body.querySelectorAll("b").map(el => el.textContent),
      ["follow", "giftbomb", "cheer", "donation"]);
  });
}

const kitFile = file => readFileSync(new URL("kit/" + file, examples), "utf8");
// One page of the kit with a drawing that only gives back elements, so the test is of the kit alone.
function kit(page, { settings = {}, lang = "en", alert, ...options } = {}) {
  const h = harness({ settings: { channel: "Ana", minutes: 5, volume: 0, ...settings }, ...options });
  const events = new Map();
  const listen = target => (type, fn) => events.set(target + type, [...(events.get(target + type) || []), fn]);
  h.streamerz.lang = lang;
  h.document.body.dataset = {};
  h.document.addEventListener = listen("document:");
  h.document.fonts = { ready: Promise.resolve() };
  h.document.documentElement.classList.toggle = () => {};
  h.ctx.addEventListener = listen("");
  h.ctx.location = { pathname: "/overlays/Set/" + page + ".html" };
  h.ctx.fetch = async () => ({ json: async () => JSON.parse(kitFile("scenes.json")) });
  vm.runInContext(kitFile("kit.js"), h.ctx);
  const el = () => { const e = makeEl("div"); h.document.body.querySelector("main").append(e); return e; };
  const at = { title: el(), line: el(), clock: el(), who: el(), social: el(), left: part => { at.part = part; } };
  const list = el();
  list.scrollHeight = list.clientHeight = 100;
  Object.defineProperty(list, "childElementCount", { get: () => list.children.length });
  const names = {}, shown = [];
  const theme = {
    hero: () => at, frame: (box, size) => { at.box = box; at.size = size; return at; },
    labels: rows => { for (const { kind } of rows) names[kind] = el(); return names; },
    alert: a => { shown.push(a); return alert ? alert(a) : new Promise(done => { h.finish = done; }); },
    chat: () => list, background() {},
  };
  h.ctx.theme = theme;
  h.done = vm.runInContext("set(theme)", h.ctx);
  h.fire = (type, detail) => { for (const fn of events.get(type) || []) fn({ detail }); };
  return Object.assign(h, { at, names, shown, list });
}
const settle = () => new Promise(done => setImmediate(done));

test("kit: every page of a set is one the kit knows, in the language and words of the streamer", () => {
  for (const [lang, title, line] of [["en", "Be right back", "Just a short break"], ["pt-BR", "Já volto", "É só uma pausinha"], ["ja", "Be right back", "Just a short break"]]) {
    const h = kit("brb-vertical", { lang });
    assert.deepEqual([h.at.title.textContent, h.at.line.textContent, h.at.who.textContent], [title, line, "Ana"]);
    h.emitSettings({ brb: " Coffee! " });
    assert.equal(h.at.title.textContent, "Coffee!");
    h.emitSettings({ brb: "" });
    assert.equal(h.at.title.textContent, title);
  }
});

test("kit: the countdown finishes, says so and starts again when the scene comes back", () => {
  const h = kit("starting");
  assert.equal(h.at.clock.textContent, "05:00");
  assert.equal(h.at.part, 1);
  h.advance(150000);
  h.runDueTimers();
  assert.deepEqual([h.at.clock.textContent, h.at.part], ["02:30", .5]);
  h.advance(150000);
  h.runDueTimers();
  assert.equal(h.at.clock.textContent, "Here we go!");
  assert.equal(h.timers.size, 0, "a finished countdown costs nothing");
  h.fire("obsSourceActiveChanged", { active: false });
  h.fire("obsSourceActiveChanged", { active: true });
  assert.equal(h.at.clock.textContent, "05:00");
});

test("kit: alerts take turns, tests save no name and a name is kept by kind", async () => {
  const h = kit("alerts");
  h.streamerz.testing = true;
  h.emitAlert({ platform: "kick", kind: "follow", user: "Test" });
  h.streamerz.testing = false;
  assert.deepEqual(h.sets, []);
  h.emitAlert({ platform: "twitch", kind: "raid", user: "Bia", args: { viewers: 40 } });
  h.emitAlert({ platform: "youtube", kind: "superchat", user: "Extra", cost: "R$ 5,00" });
  h.emitAlert({ platform: "twitch", kind: "sub", user: "Skipped", args: { fromGiftBomb: true } });
  assert.deepEqual(h.shown.map(a => a.user), ["Test"]);
  for (let i = 0; i < 3; i++) { h.finish(); await settle(); }
  assert.deepEqual(h.shown.map(a => a.title), ["New follower", "Raid: 40 viewers", "Super Chat: R$ 5,00"]);
  assert.equal(h.shown[1].amount, 40);
  assert.deepEqual(h.sets, [], "raids have no name to keep, and other platforms only when asked");
  for (const [platform, kind, name] of [["twitch", "follow", "latestFollower"], ["kick", "giftbomb", "latestSubscriber"],
    ["kick", "cheer", "latestCheerer"], ["twitch", "donation", "latestDonator"]]) {
    h.emitAlert({ platform, kind, user: kind });
    assert.deepEqual(h.sets.at(-1), { name, value: kind });
  }
  const labels = kit("labels");
  assert.equal(labels.names.Follower.textContent, "Could be you");
  labels.emitSettings(Object.fromEntries(h.sets.map(({ name, value }) => [name, value])));
  assert.deepEqual(Object.values(labels.names).map(el => el.textContent), ["follow", "giftbomb", "cheer", "donation"]);
});

test("kit: an alert that breaks or never ends lets the next one in", async () => {
  const h = kit("alerts", { alert: a => a.user === "Broken" ? Promise.reject(new Error("no picture")) : new Promise(() => {}) });
  for (const user of ["Broken", "Stuck", "Next"]) h.emitAlert({ platform: "twitch", kind: "follow", user });
  await settle();
  assert.deepEqual(h.shown.map(a => a.user), ["Broken", "Stuck"]);
  assert.deepEqual(h.logged, ["Alert: no picture"]);
  h.advance(20000);
  h.runDueTimers();
  await settle();
  assert.deepEqual(h.shown.map(a => a.user), ["Broken", "Stuck", "Next"]);
  h.fire("obsSourceActiveChanged", { active: false });
  h.emitAlert({ platform: "twitch", kind: "follow", user: "Hidden" });
  h.advance(20000);
  h.runDueTimers();
  await settle();
  assert.equal(h.shown.length, 3, "a source that is off keeps no line of alerts");
});

test("kit: chat stays inside its box and forgets what was removed", () => {
  const h = kit("chat");
  for (let i = 0; i < 40; i++) h.emitChat({ platform: "twitch", userId: String(i % 2), msgId: "m" + i, user: "u", text: "x" });
  assert.equal(h.list.children.length, 14);
  h.emitRemoved({ platform: "twitch", msgId: "m39" });
  h.emitRemoved({ platform: "twitch", userId: "0" });
  assert.equal(h.list.children.length, 6);
});

test("kit: the camera's frame sits where the scene builder puts the camera", async () => {
  for (const [page, field] of [["frame", "camera"], ["corner-vertical", "verticalCamera"]]) {
    const h = kit(page);
    await h.done;
    const layers = page.endsWith("vertical") ? "vertical" : "layers";
    const { [field]: { x, y, w, h: height } } = JSON.parse(kitFile("scenes.json")).scenes.find(s => s[layers].includes(page + ".html"));
    assert.equal(h.at.box.style.cssText, `position:absolute;left:${x}px;top:${y}px;width:${w}px;height:${height}px`);
  }
});

test("kit: a set that cannot draw says so instead of staying empty", async () => {
  const h = kit("background");
  h.ctx.theme.background = () => Promise.reject(new Error("could not load bird.webp"));
  await assert.rejects(vm.runInContext("set(theme)", h.ctx));
  assert.deepEqual(h.logged, ["background: could not load bird.webp"]);
});

test("kit: the small camera says who came last, at once, and a tall one only the name", async () => {
  const socials = [{ platform: "Twitch", handle: "@ana" }, { platform: "TikTok", handle: "@ana.live" }];
  const h = kit("corner", { settings: { socials } }), said = () => h.at.social.children.at(-1).textContent;
  await h.done;
  assert.equal(said(), "@ana");
  h.emitSettings({ latestFollower: "River" });
  assert.equal(said(), "River");
  h.emitSettings({ latestFollower: "River", main: "#123456" });
  assert.equal(said(), "River", "another setting starts nothing again");
  h.advance(7000);
  h.runDueTimers();
  assert.equal(said(), "@ana");
  h.emitSettings({ latestFollower: "River", latestCheerer: "Bia" });
  assert.equal(said(), "Bia");
  const tall = kit("corner-vertical", { settings: { socials, latestFollower: "River" } });
  await tall.done;
  assert.equal(tall.at.social.hidden, true);
  const big = kit("frame", { settings: { socials: [], latestFollower: "River" } });
  await big.done;
  assert.equal(big.at.social.hidden, true, "the big camera has the names under it");
});

// Runs before an overlay's page that may become a film. It notes what the page waits for that a film can't
// follow (chat, events, the hour, the network), keeps it from doing anything, and makes its random numbers
// the same each time, so it can be drawn twice alike.
(() => {
  const live = new Set();
  let seed = 0x5a17c9e3;
  const random = () => {
    seed = (seed + 0x6d2b79f5) | 0;
    let t = Math.imul(seed ^ (seed >>> 15), 1 | seed);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
  Math.random = random;
  crypto.getRandomValues = (list) => {
    const bytes = new Uint8Array(list.buffer, list.byteOffset, list.byteLength);
    for (let i = 0; i < bytes.length; i++) bytes[i] = random() * 256;
    return list;
  };
  const whole = (address) => { try { return new URL(address, location.href); } catch { return new URL("about:blank"); } };
  class Deaf extends EventTarget {
    constructor(address) {
      super();
      const url = whole(address);
      const asked = [...url.searchParams.getAll("topic"), ...url.searchParams.getAll("event")];
      const own = url.pathname === "/overlays/events";
      // Its own settings are drawn into the film.
      if (!own) live.add("network");
      else if (asked.some((name) => !name.startsWith("Settings."))) live.add("events");
      this.url = String(address);
      this.readyState = 0;
    }
    send() {}
    close() {}
  }
  for (const [name, at] of [["CONNECTING", 0], ["OPEN", 1], ["CLOSING", 2], ["CLOSED", 3]]) Deaf[name] = Deaf.prototype[name] = at;
  window.WebSocket = Deaf;
  window.EventSource = Deaf;
  const never = () => new Promise(() => {});
  // A file of the overlay is read as usual. Anything else can answer differently next time.
  const still = (address, method) => whole(address).origin === location.origin && String(method || "GET").toUpperCase() === "GET";
  const get = window.fetch.bind(window);
  window.fetch = (what, how) => {
    const address = what instanceof Request ? what.url : what;
    if (still(address, how?.method ?? what?.method)) return get(what, how);
    if (whole(address).pathname === "/overlays/call") {
      try { if (JSON.parse(how.body).op === "log") return Promise.resolve(new Response('{"ok":true}')); } catch {}
      live.add("events");
    } else live.add("network");
    return never();
  };
  const open = XMLHttpRequest.prototype.open;
  XMLHttpRequest.prototype.open = function (method, address, ...rest) {
    if (!still(address, method)) live.add("network");
    return open.call(this, method, address, ...rest);
  };
  navigator.sendBeacon = () => true;
  const hours = ["getHours", "getMinutes", "getSeconds", "getUTCHours", "getUTCMinutes", "getDay", "getDate", "toLocaleTimeString",
    "toLocaleDateString", "toLocaleString", "toTimeString", "toDateString", "toString"];
  for (const name of hours) {
    const real = Date.prototype[name];
    Date.prototype[name] = function (...args) { live.add("clock"); return real.apply(this, args); };
  }
  const Format = Intl.DateTimeFormat;
  Intl.DateTimeFormat = function (...args) { live.add("clock"); return new Format(...args); };
  Object.assign(Intl.DateTimeFormat, { prototype: Format.prototype, supportedLocalesOf: Format.supportedLocalesOf });
  for (const name of ["Worker", "SharedWorker"]) {
    const Real = window[name];
    if (Real) window[name] = function (...args) { live.add("worker"); return new Real(...args); };
  }
  // What the page asks Streamerz for, seen as it is asked.
  let streamerz;
  Object.defineProperty(window, "streamerz", {
    configurable: true,
    get: () => streamerz,
    set(made) {
      for (const name of ["run", "say", "set", "get", "publish", "speak", "actions", "control"]) {
        const real = made[name];
        if (typeof real !== "function") continue;
        made[name] = Object.assign((...args) => { live.add("events"); return real(...args); }, real);
      }
      streamerz = made;
    },
  });
  const plays = (address) => /\.(gif|apng)([?#]|$)/i.test(address || "") || /^data:image\/(gif|apng)/i.test(address || "");
  window.__live = () => {
    // These keep a clock of their own, which can't be moved frame by frame.
    if (document.querySelector("video, audio, iframe, object, embed")) live.add("media");
    if ([...document.images].some((i) => plays(i.currentSrc || i.src))) live.add("media");
    return [...live];
  };
  // Whether it paints its pictures itself, over a good part of the page.
  window.__drawn = () => [...document.querySelectorAll("canvas")].some((c) => {
    const box = c.getBoundingClientRect();
    return box.width * box.height > innerWidth * innerHeight / 10;
  });
  // When the animations that play only once are over.
  window.__settled = () => document.getAnimations().reduce((end, a) => {
    const t = a.effect?.getComputedTiming();
    return t && Number.isFinite(t.endTime) ? Math.max(end, (a.streamerzFrom || 0) + Number(t.endTime)) : end;
  }, 0);
})();

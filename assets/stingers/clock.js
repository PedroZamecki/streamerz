// Runs before a stinger's page: its time moves only when Streamerz asks for a frame, so every frame is
// drawn, however long it takes. CSS animations, the Web Animations API, timers and canvas loops all follow it.
(() => {
  let now = 0, next = 1;
  const frames = new Map(), timers = new Map();
  const start = Date.now();
  performance.now = () => now;
  Date.now = () => start + Math.round(now);
  window.requestAnimationFrame = (run) => (frames.set(next, run), next++);
  window.cancelAnimationFrame = (id) => { frames.delete(id); };
  const timer = (every) => (run, ms = 0, ...args) => {
    timers.set(next, { at: now + Math.max(ms, 1), ms: Math.max(ms, 1), every, run, args });
    return next++;
  };
  window.setTimeout = timer(false);
  window.setInterval = timer(true);
  window.clearTimeout = window.clearInterval = (id) => { timers.delete(id); };
  const animations = () => {
    for (const a of document.getAnimations()) {
      if (a.streamerzFrom === undefined) {
        a.pause();
        a.streamerzFrom = now;
      }
      a.currentTime = now - a.streamerzFrom;
    }
  };
  window.__frame = (at) => {
    now = at;
    for (const [id, t] of [...timers]) {
      while (timers.has(id) && t.at <= now) {
        if (t.every) t.at += t.ms; else timers.delete(id);
        if (typeof t.run === "function") t.run(...t.args);
      }
    }
    const due = [...frames.values()];
    frames.clear();
    for (const run of due) run(now);
    animations();
  };
})();

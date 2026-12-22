const frame = document.createElement("iframe");
const origin = "https://www.tiktok.com";
const pending = new Map();
// A request that failed before it reached the page: asking again is safe.
const unsent = (message, code = "not_sent") => Object.assign(new Error(message), { code });
let next = 0;
let readyResolve;
const ready = new Promise(resolve => { readyResolve = resolve; });
window.addEventListener("message", e => {
  if (e.source !== frame.contentWindow || e.origin !== origin || e.data?.streamerz !== true) return;
  if (e.data.ready) { readyResolve({ error: e.data.error, code: e.data.code }); return; }
  // The relayed live's frames: straight on to the background, which sends them to Streamerz.
  if (e.data.push) { chrome.runtime.sendMessage({ target: "bridge", push: e.data.push }).catch(() => {}); return; }
  const p = pending.get(e.data.id);
  if (p) { clearTimeout(p.timer); pending.delete(e.data.id); p.resolve(e.data.result); }
});
frame.src = origin + "/live/history/center";
document.body.append(frame);
chrome.runtime.onMessage.addListener((m, sender, reply) => {
  if (sender.id !== chrome.runtime.id || m?.target !== "offscreen") return;
  (async () => {
    const state = await Promise.race([ready, new Promise((_, reject) => {
      const timer = setTimeout(() => reject(unsent("TikTok didn't load. Try again, or log in from Accounts.")), 30000);
      ready.then(() => clearTimeout(timer));
    })]);
    if (state.error) throw unsent(state.error, state.code);
    if (!frame.contentWindow) throw unsent("TikTok frame closed");
    return new Promise(resolve => {
      const id = ++next;
      const timer = setTimeout(() => { pending.delete(id); resolve({ error: "TikTok didn't answer. Try again.", code: "unknown" }); }, 30000);
      pending.set(id, { resolve, timer });
      frame.contentWindow.postMessage({ streamerz: true, id, request: m.request }, origin);
    });
  })().then(reply, e => reply({ error: String(e.message || e), code: e.code }));
  return true;
});

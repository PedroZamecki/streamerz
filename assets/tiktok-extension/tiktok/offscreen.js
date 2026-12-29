const frame = document.createElement("iframe");
const origin = "https://www.tiktok.com";
const pending = new Map();
// A request that failed before it reached the page: asking again is safe.
const unsent = (message, code = "not_sent") => Object.assign(new Error(message), { code });
let next = 0;
let readyResolve;
const ready = new Promise(resolve => { readyResolve = resolve; });
// The relayed live's frames go to the background on one open port, and its heartbeats and acks come back on
// it. A message of its own for each costs the browser about three times the work.
let port = null;
function push(message, again = false) {
  if (!port) {
    port = chrome.runtime.connect({ name: "relay.v1" });
    port.onMessage.addListener(request => frame.contentWindow?.postMessage({ streamerz: true, request }, origin));
    // The worker stopped: the next frame wakes it, on a new port.
    port.onDisconnect.addListener(() => { port = null; });
  }
  // It can stop just before it says so. A new port wakes it again, and the frame isn't lost.
  try { port.postMessage(message); } catch (e) {
    if (again) throw e;
    port = null;
    push(message, true);
  }
}
window.addEventListener("message", e => {
  if (e.source !== frame.contentWindow || e.origin !== origin || e.data?.streamerz !== true) return;
  if (e.data.ready) { readyResolve({ error: e.data.error, code: e.data.code }); return; }
  if (e.data.push) { push(e.data.push); return; }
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

// The popup only reads the bridge's state. Everything it does is a button the user presses.
import { POPUP_PORT, MODERATION_ACCESS } from "../tiktok/protocol.js";
import { validPort } from "../tiktok/state.js";
import * as model from "./model.js";

const ext = globalThis.browser ?? chrome;
const $ = id => document.getElementById(id);
const t = text => (text ? ext.i18n.getMessage(text.key, text.args) || text.key : "");
const version = ext.runtime.getManifest().version;

let snapshot = null;
let lost = false;
let port = null;
let nextOp = 0;
let repairOpen = false;
const busy = new Set();

function setText(element, value) {
  if (element.textContent !== value) element.textContent = value;
}

function line(element, text) {
  element.hidden = !text;
  setText(element, t(text));
}

function localize() {
  document.documentElement.lang = ext.i18n.getUILanguage?.() || "en";
  for (const element of document.querySelectorAll("[data-i18n]")) element.textContent = t({ key: element.dataset.i18n });
  for (const element of document.querySelectorAll("[data-i18n-title]")) {
    const label = t({ key: element.dataset.i18nTitle });
    element.title = label;
    element.setAttribute("aria-label", label);
  }
  for (const element of document.querySelectorAll("[data-i18n-label]")) element.setAttribute("aria-label", t({ key: element.dataset.i18nLabel }));
  setText($("version"), version);
}

function renderHeader() {
  const view = model.header(snapshot, { lost });
  $("status").dataset.state = view.state;
  $("status-icon").setAttribute("href", "#i-" + view.icon);
  // A live region: only a change is announced.
  setText($("status-text"), t(view.text));
}

// The worker is gone: nothing shown before is known to be true.
function clearDesktop() {
  const unavailable = t({ key: "heartbeat_unavailable", args: [] });
  setText($("endpoint"), unavailable);
  setText($("pairing"), t({ key: "pairing_unavailable", args: [] }));
  setText($("heartbeat"), unavailable);
  for (const id of ["endpoint-details", "mismatch", "guidance", "repair-help", "port-form"]) $(id).hidden = true;
  for (const id of ["reconnect", "repair", "edit-port"]) $(id).disabled = true;
}

function renderDesktop() {
  if (lost) return clearDesktop();
  if (!snapshot) {
    const checking = t({ key: "status_checking", args: [] });
    setText($("endpoint"), checking);
    setText($("pairing"), checking);
    setText($("heartbeat"), checking);
    $("endpoint-details").hidden = true;
    $("reconnect").disabled = true;
    $("edit-port").disabled = true;
    return;
  }
  $("edit-port").disabled = false;
  const view = model.desktop(snapshot);
  setText($("endpoint"), view.endpoint ?? t({ key: "heartbeat_unavailable", args: [] }));
  setText($("endpoint-url"), view.endpointUrl ?? "");
  $("endpoint-details").hidden = !view.endpointUrl;
  setText($("pairing"), t(view.pairing));
  setText($("heartbeat"), t(view.heartbeat));
  $("mismatch").hidden = !view.mismatch;
  setText($("mismatch-update"), t(view.mismatch?.update));
  setText($("mismatch-range"), t(view.mismatch?.range));
  const showHelp = repairOpen && view.guidance?.key !== "pairing_instructions";
  line($("guidance"), view.guidance);
  $("repair-help").hidden = !showHelp;
  $("reconnect").disabled = lost || busy.has("reconnect") || !view.canReconnect;
}

function renderAccount() {
  const view = model.account(snapshot, { lost });
  $("account-status").dataset.state = view.state;
  $("account-icon").setAttribute("href", "#i-" + view.icon);
  setText($("account-text"), t(view.text));
  line($("account-handle"), view.handle);
  line($("account-room"), view.room);
  line($("account-reason"), view.reason);
  $("login").hidden = !view.showLogin;
  $("retry").hidden = !view.showRetry;
}

function renderCapacity() {
  const view = model.capacity(snapshot);
  $("capacity").hidden = !view;
  if (!view) return;
  line($("queue-line"), view.line);
  const meter = $("queue-meter");
  meter.hidden = !view.meter;
  if (view.meter) {
    meter.max = view.meter.max;
    meter.value = view.meter.value;
  }
  const parts = [t(view.state)];
  // Only a time Streamerz reported; nothing counts down here.
  if (view.nextSendAt) parts.push(t({ key: "queue_next", args: [new Date(view.nextSendAt).toLocaleTimeString()] }));
  setText($("queue-state"), parts.filter(Boolean).join(". "));
}

function renderModeration() {
  const view = model.moderation(snapshot);
  $("moderation").hidden = !view;
  if (!view) return;
  const toggle = $("moderation-switch");
  toggle.hidden = !view.controller;
  toggle.checked = view.enabled;
  toggle.disabled = lost || busy.has("moderationEnable");
  setText($("moderation-hint"), t(view.hint));
  $("moderation-counts").hidden = view.controller && !view.enabled;
  setText($("moderation-twitch"), t(view.twitch));
  setText($("moderation-youtube"), t(view.youtube));
  line($("moderation-connecting"), view.connecting);
  $("attach").hidden = !view.attach;
  $("detach").hidden = !view.detach;
}

let shownEvents = "";
function renderEvents() {
  const events = snapshot?.events ?? [];
  $("no-events").hidden = events.length > 0;
  const key = JSON.stringify(events);
  if (key === shownEvents) return;
  shownEvents = key;
  const format = new Intl.DateTimeFormat(ext.i18n.getUILanguage?.() || "en", { timeStyle: "medium" });
  $("events").replaceChildren(...events.map(event => {
    const row = $("event-row").content.firstElementChild.cloneNode(true);
    row.querySelector("use").setAttribute("href", "#i-" + eventIcon(event.code));
    const time = row.querySelector("time");
    time.dateTime = new Date(event.at).toISOString();
    time.textContent = format.format(event.at);
    row.querySelector(".component").textContent = t({ key: "component_" + event.component });
    const phrase = t({ key: "event_" + event.code.replace(".", "_") });
    row.querySelector(".phrase").textContent = event.count > 1
      ? t({ key: "diagnostics_repeated", args: [phrase, String(event.count)] }) : phrase;
    return row;
  }));
}

function eventIcon(code) {
  if (["desktop.connected", "account.ready", "pairing.saved", "moderation.attached"].includes(code)) return "circle-check";
  if (["pairing.refused", "account.loadFailed", "moderation.failed", "queue.full"].includes(code)) return "circle-alert";
  if (code.startsWith("protocol.") || ["account.loginRequired", "queue.limited", "heartbeat.missed"].includes(code)) return "triangle-alert";
  return "info";
}

function renderPrimary() {
  const primary = model.primaryAction(snapshot);
  const login = !$("login").hidden;
  $("repair").classList.toggle("primary", primary === "repair");
  $("reconnect").classList.toggle("primary", primary === "reconnect");
  $("login").classList.toggle("primary", primary === "openLive" && login);
  $("open-live").classList.toggle("primary", primary === "openLive" && !login);
}

function render() {
  renderHeader();
  renderDesktop();
  renderAccount();
  renderCapacity();
  renderModeration();
  renderEvents();
  for (const [id, action] of [["login", "login"], ["retry", "retryAccount"], ["open-live", "openLive"], ["attach", "attachCurrent"], ["detach", "detachCurrent"]]) {
    $(id).disabled = lost || busy.has(action);
  }
  renderPrimary();
}

function send(type, extra = {}) {
  if (lost || busy.has(type)) return;
  busy.add(type);
  port.postMessage({ type, opId: ++nextOp, ...extra });
  render();
}

function connect() {
  port = ext.runtime.connect({ name: POPUP_PORT });
  port.onMessage.addListener(message => {
    if (message?.type === "snapshot") {
      snapshot = message.snapshot;
    } else if (message?.type === "result") {
      busy.delete(message.action);
      if (!message.ok) setText($("announce"), t({ key: "result_" + message.code, args: [] }));
      else if (message.action === "reconnect" || message.action === "retryAccount") setText($("announce"), t({ key: "result_started", args: [] }));
    }
    render();
  });
  // The worker went away: what is shown is no longer true.
  port.onDisconnect.addListener(() => {
    lost = true;
    snapshot = null;
    busy.clear();
    render();
  });
}

function closePortForm() {
  $("port-form").hidden = true;
  $("port-error").hidden = true;
  $("port-input").removeAttribute("aria-invalid");
  $("edit-port").setAttribute("aria-expanded", "false");
  $("edit-port").focus();
}

function openPortForm() {
  $("port-input").value = String(snapshot?.pendingPort ?? snapshot?.port ?? "");
  $("port-form").hidden = false;
  $("edit-port").setAttribute("aria-expanded", "true");
  $("port-input").focus();
  $("port-input").select();
}

function toggleRepair(open) {
  repairOpen = open;
  $("repair").setAttribute("aria-expanded", String(open));
  render();
}

async function copy() {
  const text = model.report(snapshot, version);
  const box = $("report");
  try {
    await navigator.clipboard.writeText(text);
    box.hidden = true;
    setText($("copy-status"), t({ key: "diagnostics_copied", args: [] }));
  } catch {
    box.value = text;
    box.hidden = false;
    box.focus();
    box.select();
    setText($("copy-status"), t({ key: "diagnostics_copyBlocked", args: [] }));
  }
}

$("edit-port").addEventListener("click", () => ($("port-form").hidden ? openPortForm() : closePortForm()));
$("port-cancel").addEventListener("click", () => {
  if (snapshot?.pendingPort) send("cancelPairing");
  closePortForm();
});
$("port-form").addEventListener("submit", event => {
  event.preventDefault();
  const value = validPort($("port-input").value);
  $("port-error").hidden = value !== null;
  $("port-input").setAttribute("aria-invalid", String(value === null));
  if (value === null) return;
  send("beginPairing", { port: value });
  closePortForm();
});
document.addEventListener("keydown", event => {
  if (event.key !== "Escape") return;
  if (!$("port-form").hidden) {
    event.preventDefault();
    closePortForm();
  } else if (repairOpen) {
    event.preventDefault();
    toggleRepair(false);
    $("repair").focus();
  }
});
$("repair").addEventListener("click", () => {
  toggleRepair(!repairOpen);
  if (repairOpen) send("beginPairing");
});
$("reconnect").addEventListener("click", () => send("reconnect"));
$("login").addEventListener("click", () => send("login"));
$("retry").addEventListener("click", () => send("retryAccount"));
$("open-live").addEventListener("click", () => send("openLive"));
$("attach").addEventListener("click", () => send("attachCurrent"));
$("detach").addEventListener("click", () => send("detachCurrent"));
$("moderation-switch").addEventListener("change", async event => {
  const toggle = event.target;
  if (!toggle.checked) return send("moderationEnable", { enable: false });
  // Must be asked for right here, inside the click.
  const granted = await ext.permissions.request(MODERATION_ACCESS).catch(() => false);
  if (granted) send("moderationEnable", { enable: true });
  else toggle.checked = false;
});
$("copy").addEventListener("click", copy);

localize();
connect();
render();

// A source fills one OBS canvas. Only the page being shown needs its feeds.
const { page, canvas } = document.body.dataset;
const vertical = canvas === "vertical";
const width = vertical ? 1080 : 1920;
const height = vertical ? 1920 : 1080;
function add(parent, tag, text = "") {
  const el = document.createElement(tag);
  if (text) el.textContent = text;
  parent.append(el);
  return el;
}
const stage = add(document.body, "main");
function fit() {
  stage.style.transform = "scale(" + Math.min(innerWidth / width, innerHeight / height) + ")";
}
addEventListener("resize", fit);
fit();
streamerz.onSettings(s => stage.style.setProperty("--accent", s.accent));

// OBS can hide a source without hiding its browser document.
function visibility(change) {
  let shown = true;
  const update = () => change(shown && !document.hidden);
  addEventListener("obsSourceVisibleChanged", e => {
    shown = e.detail.visible;
    update();
  });
  document.addEventListener("visibilitychange", update);
  update();
}

function background() {
  const layer = add(stage, "canvas");
  layer.width = width / 2;
  layer.height = height / 2;
  const ctx = layer.getContext("2d");
  // Draw fresh random values in batches so even a long broadcast has no loop.
  const pool = new Uint32Array(512);
  let index = 0;
  function random() {
    if (!index) crypto.getRandomValues(pool);
    const n = pool[index] / 4294967296;
    index = (index + 1) % pool.length;
    return n;
  }
  const draw = sky(ctx, layer.width, layer.height, random);
  let timer;
  function tick() {
    draw();
    timer = setTimeout(tick, 50);
  }
  visibility(visible => {
    clearTimeout(timer);
    if (visible) tick();
  });
}

function identity(parent) {
  const name = add(parent, "strong");
  const social = add(parent, "address");
  let rows = [], timer, shown, index = 0;
  function rotate() {
    clearTimeout(timer);
    social.hidden = !rows.length;
    if (!shown || !rows.length) return;
    const { platform, handle } = rows[index++ % rows.length];
    const brand = platform.toLowerCase();
    social.replaceChildren();
    // Instagram and X use the bundled Simple Icons artwork (CC0).
    const logo = add(social, "img");
    logo.src = ["instagram", "x"].includes(brand) ? brand + ".svg" : streamerz.logo(brand);
    add(social, "span", handle);
    if (rows.length > 1) timer = setTimeout(rotate, 7000);
  }
  let previous;
  streamerz.onSettings(s => {
    name.textContent = s.channel || "Your name";
    const key = JSON.stringify(s.socials);
    if (key === previous) return;
    previous = key;
    rows = (s.socials || []).filter(row => row.handle && row.platform);
    index = 0;
    rotate();
  });
  visibility(on => { shown = on; rotate(); });
}

function screen() {
  const hero = add(stage, "article");
  const header = add(hero, "header");
  add(header, "i");
  const title = add(hero, "h1");
  const first = add(title, "span");
  const second = add(title, "em");
  const detail = add(hero, "p");
  identity(add(hero, "footer"));
  if (page !== "starting") {
    const brb = page === "brb";
    first.textContent = brb ? "Be right" : "Ending";
    second.textContent = brb ? "back" : "soon";
    detail.textContent = brb ? "Taking a short break" : "Thanks for hanging out!";
    return;
  }
  first.textContent = "Starting";
  let start = Date.now(), timer, active = true;
  const two = n => String(n).padStart(2, "0");
  function tick() {
    clearTimeout(timer);
    if (!active) return;
    const duration = (streamerz.settings.minutes ?? 5) * 60000;
    const left = Math.max(0, start + duration - Date.now());
    const sec = Math.ceil(left / 1000);
    second.textContent = sec ? "soon" : "now";
    detail.textContent = sec ? two(Math.floor(sec / 60)) + ":" + two(sec % 60) : "Welcome in!";
    hero.classList.toggle("counting", !!sec);
    hero.style.setProperty("--remaining", duration ? left / duration : 0);
    if (sec) timer = setTimeout(tick, left % 1000 || 1000);
  }
  addEventListener("obsSourceActiveChanged", e => {
    active = e.detail.active;
    if (active) start = Date.now();
    tick();
  });
  streamerz.onSettings(tick);
}

async function frame() {
  // Read the same rectangle the scene builder uses, including for the corner camera.
  const { scenes } = await (await fetch("scenes.json")).json();
  const scene = scenes.find(s => s[vertical ? "vertical" : "layers"].includes(
    page + (vertical ? "-vertical" : "") + ".html"));
  const { x, y, w, h } = scene[vertical ? "verticalCamera" : "camera"];
  const border = add(stage, "section");
  border.style.cssText = "left:" + x + "px;top:" + y + "px;width:" + w + "px;height:" + h + "px";
  const plate = add(border, "footer");
  add(plate, "i");
  identity(plate);
}

const categories = {
  follow: "Follower", sub: "Subscriber", resub: "Subscriber", giftsub: "Subscriber",
  giftbomb: "Subscriber", member: "Subscriber", cheer: "Cheerer",
  donation: "Donator", superchat: "Donator", supersticker: "Donator"
};
function latest({ platform, kind }) {
  if (platform !== "twitch" && platform !== "kick" && !streamerz.settings.allPlatforms) return;
  if (Object.hasOwn(categories, kind)) return "latest" + categories[kind];
}

function labels() {
  const bar = add(stage, "nav");
  const names = {};
  for (const [label, icon] of [["Follower", "heart"], ["Subscriber", "star"], ["Cheerer", "gem"], ["Donator", "gift"]]) {
    const item = add(bar, "div");
    add(item, "img").src = streamerz.icon(icon);
    add(item, "small", "Latest " + label.toLowerCase());
    names["latest" + label] = add(item, "b");
  }
  // Saved group values arrive with settings, including on reconnect.
  streamerz.onSettings(s => {
    for (const [key, el] of Object.entries(names)) el.textContent = s[key] || "Be the first";
  });
  streamerz.alerts(a => {
    const key = latest(a);
    if (key) names[key].textContent = a.user || "Anonymous";
  });
}

let audio;
function chime(kind) {
  const volume = streamerz.settings.volume / 100;
  if (!volume || !window.AudioContext) return;
  audio ??= new AudioContext();
  if (audio.state === "suspended") audio.resume();
  const notes = { Follower: [523, 784], Subscriber: [523, 659, 988],
    Cheerer: [784, 1047, 1319], Donator: [659, 988, 1175, 1568] };
  const melody = notes[categories[kind]] || [392, 659];
  melody.forEach((pitch, i) => {
    const tone = audio.createOscillator(), gain = audio.createGain();
    const at = audio.currentTime + i * .095;
    tone.frequency.value = pitch;
    gain.gain.setValueAtTime(0, at);
    gain.gain.linearRampToValueAtTime(.12 * volume, at + .012);
    gain.gain.exponentialRampToValueAtTime(.0001, at + .36);
    tone.connect(gain).connect(audio.destination);
    tone.start(at);
    tone.stop(at + .37);
  });
}

function alerts() {
  // This layer is present even during breaks. Keep one write in flight per label.
  const saving = new Map();
  async function save(key, user) {
    if (saving.has(key)) {
      saving.set(key, user);
      return;
    }
    do {
      saving.set(key, user);
      try { await streamerz.set(key, user); }
      catch (e) { streamerz.log("Could not save " + key + ": " + e.message); }
      if (saving.get(key) === user) break;
      user = saving.get(key);
    } while (true);
    saving.delete(key);
  }
  const titles = {
    follow: "New follower", sub: "New subscriber", resub: "Resubscribed", member: "New member",
    gift: "New gift", giftsub: "Gift sub", giftbomb: "Gift subs", cheer: "Cheer", raid: "Incoming raid",
    donation: "Donation", superchat: "Super Chat", supersticker: "Super Sticker", reward: "Reward redeemed"
  };
  const queue = [];
  function next() {
    if (!queue.length) return;
    const { title, user, icon, kind } = queue.shift();
    const card = add(stage, "aside");
    add(card, "img").src = streamerz.icon(icon || "sparkles");
    const text = add(card, "div");
    add(text, "small", title);
    add(text, "b", user);
    card.addEventListener("animationend", e => {
      if (e.target !== card) return;
      card.remove();
      next();
    });
    chime(kind);
  }
  let active = true;
  addEventListener("obsSourceActiveChanged", e => {
    active = e.detail.active;
    if (!active) {
      queue.length = 0;
      stage.replaceChildren();
    }
  });
  streamerz.alerts(a => {
    const { kind, args = {}, platform, icon } = a;
    if (!active || !kind || args.fromGiftBomb || (Number(args.giftType) === 1 && !args.repeatEnd)) return;
    const key = latest(a), user = a.user || "Anonymous";
    if (key && !streamerz.testing && !streamerz.preview) save(key, user);
    if (queue.length >= 12) return;
    let title = titles[kind] || a.event;
    if (!title) return;
    const amount = args.bits || args["kicks.amount"] || args.kicks || args.amount || a.cost;
    if (kind === "cheer" && amount) title = amount + (platform === "kick" ? " Kicks" : " bits");
    if (kind === "raid" && args.viewers) title += " / " + args.viewers + " viewers";
    if (kind === "giftbomb" && args.gifts) title = args.gifts + " gift subs";
    queue.push({ title, user, icon, kind });
    if (!stage.firstChild) next();
  });
}

function chat() {
  const feed = add(stage, "div");
  add(feed, "h2", "Live chat");
  const list = add(feed, "section");
  streamerz.chat(line => {
    if (line.deleted) return;
    list.append(streamerz.line(line, { badges: false }));
    while (list.childElementCount > 1 && (list.childElementCount > 12 || list.scrollHeight > list.clientHeight)) {
      list.firstChild.remove();
    }
  }, { history: 8, removed({ platform, msgId, userId }) {
    for (const row of [...list.children]) {
      const { user, msg } = row.dataset;
      if (user.startsWith(platform + ":") && (!userId || user === platform + ":" + userId) &&
          (!msgId || msg === msgId)) row.remove();
    }
  }});
}

streamerz.waitFor(({ background, starting: screen, ending: screen, brb: screen, frame, corner: frame, labels, alerts, chat })[page]());

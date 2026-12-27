// What the pages of a set share: which page this is, the settings, the countdown, the names, the alerts one
// at a time and the chat. theme.js draws them: it calls set({background, hero, frame, labels, alert, chat}).
// Every page fills one OBS canvas, 1920x1080 or 1080x1920 for the names that end in -vertical.
const name = decodeURIComponent(location.pathname.split("/").pop()).replace(/\.html$/, "");
const vertical = name.endsWith("-vertical");
const page = name.replace("-vertical", "");
const width = vertical ? 1080 : 1920;
const height = vertical ? 1920 : 1080;
document.title = name;
document.documentElement.classList.toggle("vertical", vertical);
document.body.dataset.page = page;

function add(parent, tag, className = "", text = "") {
  const el = document.createElement(tag);
  if (className) el.className = className;
  if (text) el.textContent = text;
  parent.append(el);
  return el;
}
const stage = add(document.body, "main");
const scale = () => { stage.style.transform = "scale(" + Math.min(innerWidth / width, innerHeight / height) + ")"; };
addEventListener("resize", scale);
scale();

const words = {
  en: {
    starting: "Starting soon", brb: "Be right back", ending: "See you soon", now: "Here we go!",
    startingLine: "Grab a drink, find a seat", brbLine: "Just a short break", endingLine: "Thanks for hanging out!",
    chat: "Chat", first: "Could be you", Follower: "Latest follower", Subscriber: "Latest sub", Cheerer: "Latest cheer", Donator: "Latest tip",
    follow: "New follower", sub: "New subscriber", resub: "Subscribed again", member: "New member", gift: "Gift", giftsub: "Gifted a sub",
    giftbomb: "Gifted subs", cheer: "Cheer", raid: "Raid", donation: "Tip", superchat: "Super Chat", supersticker: "Super Sticker",
    reward: "Reward", viewers: "viewers", someone: "Someone",
  },
  pt: {
    starting: "Já vai começar", brb: "Já volto", ending: "Até a próxima", now: "Começou!",
    startingLine: "Pegue algo pra beber e se ajeite", brbLine: "É só uma pausinha", endingLine: "Valeu demais pela companhia!",
    chat: "Chat", first: "Pode ser você", Follower: "Último seguidor", Subscriber: "Último inscrito", Cheerer: "Últimos bits", Donator: "Última doação",
    follow: "Novo seguidor", sub: "Novo inscrito", resub: "Inscrito de novo", member: "Novo membro", gift: "Presente", giftsub: "Deu uma inscrição",
    giftbomb: "Deu inscrições", cheer: "Bits", raid: "Raid", donation: "Doação", superchat: "Super Chat", supersticker: "Super Sticker",
    reward: "Recompensa", viewers: "pessoas", someone: "Alguém",
  },
};
const own = ["starting", "startingLine", "brb", "brbLine", "ending", "endingLine"];
// The streamer's own words first, then the language Streamerz is in.
const say = key => own.includes(key) && (streamerz.settings[key] || "").trim() ||
  (words[streamerz.lang.slice(0, 2)] || words.en)[key];

// Colours and fonts are settings, so every page of the set follows them at once.
streamerz.onSettings(s => {
  for (const key of ["main", "second"]) if (s[key]) stage.style.setProperty("--" + key, s[key]);
  for (const key of ["display", "text", "hand"]) if (s[key]) stage.style.setProperty("--" + key, JSON.stringify(s[key]));
});

// OBS can hide a source without hiding its page.
function visibility(change) {
  let shown = true;
  const update = () => change(shown && !document.hidden);
  addEventListener("obsSourceVisibleChanged", e => { shown = e.detail.visible; update(); });
  document.addEventListener("visibilitychange", update);
  update();
}

// Makes a text as large as fits its box, from `most` pixels down to `least`.
function fit(el, most, least = 18) {
  const now = () => {
    let size = most;
    el.style.fontSize = size + "px";
    while (size > least && (el.scrollWidth > el.clientWidth + 1 || el.scrollHeight > el.clientHeight + 1)) {
      size = Math.max(least, Math.floor(size * .94));
      el.style.fontSize = size + "px";
    }
  };
  now();
  // A font arrives after the first drawing.
  document.fonts.ready.then(now);
}

// A loop of 12 seconds drawn on a canvas. It listens to nothing, so "Make OBS lighter" can turn it into a film.
const LOOP = 12;
function loop(draw, { w = width, h = height, fps = 30 } = {}) {
  const canvas = add(stage, "canvas");
  canvas.width = w;
  canvas.height = h;
  const ctx = canvas.getContext("2d");
  let timer, began;
  function tick() {
    began ??= performance.now();
    draw(ctx, (performance.now() - began) / 1000 % LOOP);
    timer = setTimeout(tick, 1000 / fps);
  }
  visibility(on => { clearTimeout(timer); if (on) tick(); });
  return canvas;
}

const picture = src => new Promise((ok, fail) => {
  const img = new Image();
  img.onload = () => ok(img);
  img.onerror = () => fail(new Error("could not load " + src));
  img.src = src;
});

const events = { Follower: "heart", Subscriber: "star", Cheerer: "gem", Donator: "hand-coins" };
// The streamer's name, and their socials one after another. The small camera also says who came last, so the game
// needs no row of names over it; on a tall canvas it only has room for the name.
function identity(who, social, corner) {
  let rows = [], timer, shown, index = 0, before;
  function turn() {
    clearTimeout(timer);
    social.hidden = !rows.length;
    if (!shown || !rows.length) return;
    const { platform = "", handle, event } = rows[index++ % rows.length];
    const brand = platform.toLowerCase();
    social.replaceChildren();
    social.classList.toggle("latest", !!event);
    // Instagram's and X's logos come with the set (Simple Icons, CC0).
    add(social, "img").src = event ? streamerz.icon(event, getComputedStyle(social).color) : ["instagram", "x"].includes(brand) ? brand + ".svg" : streamerz.logo(brand);
    add(social, "span", "one", handle);
    if (rows.length > 1) timer = setTimeout(turn, 7000);
  }
  streamerz.onSettings(s => {
    who.textContent = s.channel || "Your name";
    rows = corner && vertical ? [] : (s.socials || []).filter(row => row.handle && row.platform);
    if (corner && !vertical) for (const kind in events) if (s["latest" + kind]) rows.push({ event: events[kind], handle: s["latest" + kind] });
    const now = rows.map(row => JSON.stringify(row));
    if (before && now.join() === before.join()) return;
    // A name that just came shows at once.
    index = before ? Math.max(0, now.findIndex(row => !before.includes(row))) : 0;
    before = now;
    turn();
  });
  visibility(on => { shown = on; turn(); });
}

// The waiting screens. theme.hero() gives back the elements to write in: {title, line, clock, who, social}.
function hero(theme) {
  const at = theme.hero(page);
  if (at.who) identity(at.who, at.social);
  const write = () => {
    at.title.textContent = say(page);
    at.line.textContent = say(page + "Line");
    at.ready?.();
  };
  streamerz.onSettings(write);
  if (page !== "starting") return void at.clock?.remove();
  let start = Date.now(), timer, active = true;
  const two = n => String(n).padStart(2, "0");
  function tick() {
    clearTimeout(timer);
    if (!active) return;
    const left = Math.max(0, start + (streamerz.settings.minutes ?? 5) * 60000 - Date.now());
    const sec = Math.ceil(left / 1000);
    at.left?.(left / ((streamerz.settings.minutes ?? 5) * 60000 || 1));
    at.clock.classList.toggle("done", !sec);
    at.clock.textContent = sec ? two(Math.floor(sec / 60)) + ":" + two(sec % 60) : say("now");
    if (sec) timer = setTimeout(tick, left % 1000 || 1000);
  }
  addEventListener("obsSourceActiveChanged", e => {
    active = e.detail.active;
    if (active) start = Date.now();
    tick();
  });
  streamerz.onSettings(tick);
}

async function frame(theme) {
  // The same rectangle the scene builder gives the camera.
  const { scenes } = await (await fetch("scenes.json")).json();
  const scene = scenes.find(s => s[vertical ? "vertical" : "layers"].includes(name + ".html"));
  const { x, y, w, h } = scene[vertical ? "verticalCamera" : "camera"];
  const box = add(stage, "section");
  box.style.cssText = `position:absolute;left:${x}px;top:${y}px;width:${w}px;height:${h}px`;
  const { who, social } = theme.frame(box, { w, h, corner: page === "corner" });
  identity(who, social, page === "corner");
}

const groups = {
  follow: "Follower", sub: "Subscriber", resub: "Subscriber", giftsub: "Subscriber", giftbomb: "Subscriber", member: "Subscriber",
  cheer: "Cheerer", donation: "Donator", superchat: "Donator", supersticker: "Donator",
};
function latest({ platform, kind }) {
  if (platform !== "twitch" && platform !== "kick" && !streamerz.settings.allPlatforms) return;
  if (Object.hasOwn(groups, kind)) return "latest" + groups[kind];
}

function labels(theme) {
  const names = theme.labels(["Follower", "Subscriber", "Cheerer", "Donator"].map(kind => ({ kind, title: say(kind) })));
  const show = (key, text) => { names[key].textContent = text; };
  streamerz.onSettings(s => { for (const key in names) show(key, s["latest" + key] || say("first")); });
  streamerz.alerts(a => {
    const key = latest(a);
    if (key) show(key.slice(6), a.user || say("someone"));
  });
}

const sounds = { follow: "follow", sub: "subscription", resub: "subscription", member: "subscription", giftsub: "gifted", giftbomb: "gifted",
  gift: "gifted", cheer: "cheer", raid: "raid", donation: "tip", superchat: "tip", supersticker: "tip" };
function ring(kind) {
  const volume = (streamerz.settings.volume ?? 35) / 100;
  if (!volume) return;
  const audio = new Audio("sounds/" + (sounds[kind] || "follow") + ".wav");
  audio.volume = volume;
  audio.play().catch(() => {});
}
// A set can make its own sounds instead, out of tones and noise: theme.sound(alert, {tone, noise}). No files, and
// nothing stays awake once the last one has faded.
let player, hush, dust;
function instrument() {
  const volume = (streamerz.settings.volume ?? 35) / 100;
  if (!volume) return;
  player ??= new AudioContext();
  player.resume().catch(() => {});
  const out = new GainNode(player, { gain: volume }), start = player.currentTime + .04;
  out.connect(player.destination);
  let end = 0;
  const shape = (source, { at = 0, long = .3, level = .5, attack = .005 }) => {
    const gain = new GainNode(player, { gain: 0 }), from = start + at;
    gain.gain.setValueAtTime(0, from);
    gain.gain.linearRampToValueAtTime(level, from + attack);
    gain.gain.exponentialRampToValueAtTime(.0001, from + long);
    source.connect(gain).connect(out);
    end = Math.max(end, at + long);
    clearTimeout(hush);
    hush = setTimeout(() => player.suspend(), end * 1000 + 400);
    return from;
  };
  return {
    tone({ from = 440, to = from, type = "sine", ...how }) {
      const voice = new OscillatorNode(player, { type, frequency: from }), at = shape(voice, how), long = how.long ?? .3;
      voice.frequency.exponentialRampToValueAtTime(to, at + long);
      voice.start(at);
      voice.stop(at + long + .05);
    },
    noise({ from = 1200, to = from, width = 1, ...how }) {
      if (!dust) {
        dust = player.createBuffer(1, player.sampleRate * 2, player.sampleRate);
        const data = dust.getChannelData(0);
        for (let i = 0; i < data.length; i++) data[i] = Math.random() * 2 - 1;
      }
      const source = new AudioBufferSourceNode(player, { buffer: dust, loop: true }), band = new BiquadFilterNode(player, { type: "bandpass", frequency: from, Q: width });
      const at = shape(source.connect(band), how), long = how.long ?? .3;
      band.frequency.exponentialRampToValueAtTime(to, at + long);
      source.start(at, Math.random());
      source.stop(at + long + .05);
    },
  };
}

function alerts(theme) {
  // This page is in every scene, so it also saves the latest names. One write at a time for each.
  const saving = new Map();
  async function save(key, user) {
    if (saving.has(key)) return void saving.set(key, user);
    do {
      saving.set(key, user);
      try { await streamerz.set(key, user); }
      catch (e) { streamerz.log("Could not save " + key + ": " + e.message); }
      if (saving.get(key) === user) break;
      user = saving.get(key);
    } while (true);
    saving.delete(key);
  }
  const queue = [];
  let active = true, showing = false;
  async function next() {
    if (showing || !queue.length) return;
    showing = true;
    const alert = queue.shift();
    const play = theme.sound && instrument();
    if (play) theme.sound(alert, play);
    else if (!theme.sound) ring(alert.kind);
    let limit;
    try {
      // An animation that never ends (a page the browser stopped drawing) must not hold the others back.
      await Promise.race([theme.alert(alert), new Promise(done => { limit = setTimeout(done, 20000); })]);
    } catch (e) { streamerz.log("Alert: " + e.message); }
    clearTimeout(limit);
    stage.replaceChildren();
    showing = false;
    next();
  }
  addEventListener("obsSourceActiveChanged", e => {
    active = e.detail.active;
    if (!active) queue.length = 0;
  });
  streamerz.alerts(a => {
    const { kind, args = {}, platform } = a;
    // A gift bomb is one alert, and so is a TikTok combo: its last tick.
    if (!active || !kind || args.fromGiftBomb || (Number(args.giftType) === 1 && !args.repeatEnd)) return;
    const key = latest(a), user = a.user || say("someone");
    if (key && !streamerz.testing && !streamerz.preview) save(key, user);
    if (queue.length >= 12) return;
    let title = say(kind) || a.event;
    if (!title) return;
    const amount = args.bits || args["kicks.amount"] || args.kicks || args.amount || a.cost;
    if (kind === "cheer" && amount) title = amount + (platform === "kick" ? " Kicks" : " bits");
    else if (["donation", "superchat"].includes(kind) && a.cost) title += ": " + a.cost;
    if (kind === "raid" && args.viewers) title += ": " + args.viewers + " " + say("viewers");
    if (kind === "giftbomb" && args.gifts) title += ": " + args.gifts;
    queue.push({ title, user, kind, message: a.text || "", platform,
      amount: Number({ raid: args.viewers, giftbomb: args.gifts }[kind]) || 0 });
    next();
  });
}
// The animation of an alert: resolves when `el` ends the one called `name` in the CSS.
const ended = (el, animation) => new Promise(done => el.addEventListener("animationend", e => {
  if (e.target === el && e.animationName === animation) done();
}));

function chat(theme) {
  const list = theme.chat();
  streamerz.chat(line => {
    if (line.deleted) return;
    const row = streamerz.line(line, { badges: false });
    theme.line?.(row, line);
    list.append(row);
    while (list.childElementCount > 1 && (list.childElementCount > (theme.most || 14) || list.scrollHeight > list.clientHeight)) list.firstChild.remove();
  }, { history: 8, removed({ platform, msgId, userId }) {
    for (const row of [...list.children]) {
      const { user, msg } = row.dataset;
      if (user.startsWith(platform + ":") && (!userId || user === platform + ":" + userId) && (!msgId || msg === msgId)) row.remove();
    }
  }});
}

// One bad picture or setting must not leave the page empty without a word.
async function set(theme) {
  const run = { background: () => theme.background(), starting: hero, brb: hero, ending: hero, frame, corner: frame, labels, alerts, chat, ...theme.pages };
  try { await streamerz.waitFor(run[page](theme)); }
  catch (e) { streamerz.log(page + ": " + e.message); throw e; }
}

// Optional building blocks for the kit's standard camera and the space beside it.
function byline(parent) {
  const line = add(parent, "div", "byline");
  return { who: add(line, "strong", "one"), social: add(line, "address") };
}
function creditsRow(items) {
  const strip = add(stage, "div", "credits"), names = {};
  for (const { kind, title } of items) {
    const label = add(strip, "div");
    add(label, "small", "one", title);
    names[kind] = add(label, "b", "one");
  }
  return names;
}
function messages() {
  const sheet = add(stage, "article", "messages");
  add(sheet, "h2", "display", say("chat"));
  return add(sheet, "div", "lines");
}
function announcement({ title, user, message, platform }) {
  const card = add(stage, "aside", "arrival"), heading = add(card, "header");
  if (platform) add(heading, "img", "sz-platform").src = streamerz.logo(platform);
  add(heading, "span", "one", title);
  const person = add(card, "b", "display one", user);
  if (message) add(card, "p", "few", message);
  fit(person, 84, 32);
  return ended(card, "leave");
}

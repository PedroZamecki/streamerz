// Prints of 1700s and 1800s naturalists, cut out with scissors and glued on paper. CREDITS.txt says whose they are.
const TAU = Math.PI * 2;

async function background() {
  const names = ["bird", "poppy", "roses", "coreopsis", "nemophila", "amanita", "pineapple", "teal", "blue"];
  const all = await Promise.all([...names, "crumpled"].map(n => picture(n + ".webp")));
  const paper = all.pop(), art = {};
  // Every print once with its shadow, so a frame only copies pictures.
  names.forEach((n, i) => {
    const c = document.createElement("canvas"), ctx = c.getContext("2d");
    c.width = all[i].width + 60;
    c.height = all[i].height + 60;
    ctx.shadowColor = "#0007";
    ctx.shadowBlur = 16;
    ctx.shadowOffsetY = 9;
    ctx.drawImage(all[i], 30, 30);
    art[n] = c;
  });
  // [print, x and y of its foot, size, turn, how far it sways, its place in the loop]
  const plants = vertical ? [
    ["nemophila", 130, 700, .95, -.25, .015, 0], ["pineapple", 1010, 800, .8, .2, .012, .3], ["amanita", 60, 1420, .9, .12, .01, .6],
    ["coreopsis", 1010, 1500, 1, -.14, .02, .2], ["poppy", 220, 1960, 1, -.08, .02, .5], ["roses", 850, 1960, 1.02, .1, .015, .8],
    ["bird", 930, 470, .8, .04, .008, .1],
  ] : [
    ["nemophila", 640, 330, .7, 2.9, .012, 0], ["coreopsis", 1190, 1140, .85, .1, .02, .2], ["amanita", 690, 1130, .72, -.12, .01, .6],
    ["pineapple", 1800, 640, .8, .24, .01, .3], ["poppy", 170, 1120, 1.06, -.05, .018, .5], ["roses", 1690, 1130, 1.02, .05, .014, .8],
    ["bird", 200, 650, .84, -.06, .008, .1],
  ];
  const wings = vertical ? [["teal", 760, 330, 150, 90, .8, 0], ["blue", 250, 1500, 110, 130, .7, .4]]
    : [["teal", 1330, 130, 210, 70, .78, 0], ["blue", 980, 960, 330, 60, .62, .45]];
  const ground = document.createElement("canvas");
  ground.width = width;
  ground.height = height;
  streamerz.onSettings(() => {
    const ctx = ground.getContext("2d");
    ctx.globalCompositeOperation = "source-over";
    ctx.fillStyle = getComputedStyle(stage).getPropertyValue("--main");
    ctx.fillRect(0, 0, width, height);
    ctx.globalCompositeOperation = "multiply";
    for (let x = 0; x < width; x += 900) for (let y = 0; y < height; y += 900) ctx.drawImage(paper, x, y);
    const dark = ctx.createRadialGradient(width / 2, height / 2, Math.min(width, height) * .3, width / 2, height / 2, Math.hypot(width, height) * .56);
    dark.addColorStop(0, "#fff");
    dark.addColorStop(1, "#8f8b7c");
    ctx.fillStyle = dark;
    ctx.fillRect(0, 0, width, height);
  });
  loop((ctx, t) => {
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    ctx.drawImage(ground, 0, 0);
    for (const [name, x, y, size, turn, sway, phase] of plants) {
      const img = art[name], a = turn + sway * Math.sin((t / LOOP * 3 + phase) * TAU);
      ctx.setTransform(size * Math.cos(a), size * Math.sin(a), -size * Math.sin(a), size * Math.cos(a), x, y);
      ctx.drawImage(img, -img.width / 2, -img.height);
    }
    // They fly in a figure of eight: two turns of the head for each round, and wings that rest now and then.
    for (const [name, x, y, rx, ry, size, phase] of wings) {
      const img = art[name], p = (t / LOOP + phase) * TAU;
      const dx = Math.cos(p) * rx, dy = 2 * Math.cos(2 * p) * ry, a = Math.atan2(dy, dx) * .5 + (dx < 0 ? -.4 : .4);
      const beat = .62 + .38 * Math.cos(t / LOOP * 26 * TAU + 1.6 * Math.sin(p * 2));
      ctx.setTransform(size * beat * Math.cos(a), size * beat * Math.sin(a), -size * Math.sin(a), size * Math.cos(a),
        x + Math.sin(p) * rx, y + Math.sin(2 * p) * ry - beat * 14);
      ctx.drawImage(img, -img.width / 2, -img.height / 2);
    }
  });
}

// The edges of a sheet torn by hand. `sides` are the torn ones: any of t, r, b, l.
function torn(el, sides, step = 13, deep = 9) {
  const w = el.offsetWidth, h = el.offsetHeight, points = [];
  let seed = w + h;
  const rough = side => { seed = seed * 16807 % 2147483647; return sides.includes(side) ? Math.round(seed % 1000 / 1000 * deep) : 0; };
  for (let x = 0; x < w; x += step) points.push([x, rough("t")]);
  for (let y = 0; y < h; y += step) points.push([w - rough("r"), y]);
  for (let x = w; x > 0; x -= step) points.push([x, h - rough("b")]);
  for (let y = h; y > 0; y -= step) points.push([rough("l"), y]);
  el.style.clipPath = "polygon(" + points.map(([x, y]) => x + "px " + y + "px").join(",") + ")";
}
function stamp(parent, print, value = "") {
  const el = add(parent, "figure"), face = add(add(el, "div", "holes"), "div");
  add(face, "img").src = print + ".webp";
  add(face, "small", "", value);
  return el;
}
let marks = 0;
// A round postmark: words around it, and an element in the middle.
function postmark(parent, top, bottom, waves = true) {
  const el = add(parent, "div", "mark"), id = "ring" + ++marks;
  el.innerHTML = `<svg viewBox="0 0 420 240"><path id="${id}" d="M36 120a84 84 0 0 1 168 0" fill="none"/><path id="${id}b" d="M20 120a100 100 0 0 0 200 0" fill="none"/>
    <circle cx="120" cy="120" r="114"/><circle cx="120" cy="120" r="72"/>${(waves ? [0, 1, 2, 3, 4] : []).map(i => `<path d="M${232 - Math.abs(i - 2) * 9} ${70 + i * 25}q23-18 46 0t46 0t46 0t46 0"/>`).join("")}
    <text><textPath href="#${id}" startOffset="50%"></textPath></text><text><textPath href="#${id}b" startOffset="50%"></textPath></text></svg>`;
  const [a, b] = el.querySelectorAll("textPath");
  a.textContent = top;
  b.textContent = bottom;
  return { el, top: a, middle: add(el, "b") };
}
const today = () => new Date().toLocaleDateString(streamerz.lang, { day: "2-digit", month: "short", year: "numeric" }).replace(/\.| de\b/g, "").toUpperCase();
function butterfly(parent, print) {
  const el = add(parent, "div", "butterfly " + print);
  add(el, "i");
  add(el, "i");
  return el;
}

function postcard(page) {
  const card = add(stage, "div", "card");
  add(card, "small", "post", "CARTE POSTALE");
  const title = add(card, "h1"), line = add(card, "p", "hand");
  stamp(card, { starting: "bird", brb: "amanita", ending: "roses" }[page], { starting: "I", brb: "II", ending: "III" }[page]);
  const mark = postmark(card, "", today());
  const to = add(card, "div", "to");
  const who = add(to, "strong", "one hand"), social = add(to, "address", "hand");
  add(to, "hr");
  butterfly(card, page === "brb" ? "blue" : "teal");
  streamerz.onSettings(s => { mark.top.textContent = (s.channel || "Streamerz").slice(0, 18).toUpperCase(); });
  if (page !== "starting") mark.middle.textContent = new Date().toLocaleTimeString(streamerz.lang, { hour: "2-digit", minute: "2-digit", hour12: false });
  return { title, line, clock: page === "starting" ? mark.middle : null, who, social, ready: () => { fit(title, 158, 60); fit(line, 74, 36); } };
}

const prints = { follow: "bird", sub: "roses", resub: "roses", member: "roses", giftsub: "pineapple", giftbomb: "pineapple", gift: "pineapple",
  cheer: "coreopsis", raid: "poppy", donation: "amanita", superchat: "amanita", supersticker: "nemophila", reward: "nemophila" };

set({
  background,
  hero: postcard,
  frame(box, { corner }) {
    if (corner) box.classList.add("corner");
    for (const side of ["t", "l", "b", "r"]) add(box, "span", "edge " + side);
    add(box, "span", "tape one-side");
    add(box, "span", "tape other");
    if (!corner) add(box, "img", "sprig").src = "coreopsis.webp";
    butterfly(box, "teal");
    const caption = add(box, "div", "caption");
    return { who: add(caption, "strong", "one hand"), social: add(caption, "address", "hand") };
  },
  labels(items) {
    const row = add(stage, "div", "row"), names = {};
    for (const { kind, title } of items) {
      const cell = add(row, "div");
      stamp(cell, { Follower: "bird", Subscriber: "roses", Cheerer: "coreopsis", Donator: "amanita" }[kind]);
      const slip = add(cell, "div", "slip");
      add(slip, "small", "one", title);
      names[kind] = add(slip, "b", "one hand");
      torn(slip, "r");
    }
    return names;
  },
  alert({ title, user, kind, message, amount }) {
    const letter = add(stage, "div", "letter"), sheet = add(letter, "div", "sheet");
    torn(sheet, "tb");
    stamp(letter, prints[kind] || "nemophila", amount ? String(amount) : "");
    postmark(letter, title.length > 22 ? title.slice(0, 21) + "…" : title.toUpperCase(), today(), false);
    add(sheet, "small", "one", title);
    const name = add(sheet, "div", "hand one user", user);
    if (message) add(sheet, "p", "", message);
    fit(name, 128, 52);
    butterfly(letter, "blue");
    return ended(letter, "leave");
  },
  chat() {
    const shade = add(stage, "div", "notes"), sheet = add(shade, "div", "sheet");
    add(shade, "span", "tape");
    const head = add(sheet, "h2");
    streamerz.onSettings(() => { head.textContent = say("chat"); });
    torn(sheet, "b", 11, 14);
    return add(sheet, "div", "lines");
  },
});

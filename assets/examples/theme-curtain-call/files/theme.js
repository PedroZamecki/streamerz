// A theatre. The camera is the whole stage, chat is the front rows, and for an alert the curtain closes in, the
// spotlight comes on and a sign is let down.
const lines = {
  en: { up: "Curtain up in", starting: "Tonight", brb: "Intermission", ending: "The end" },
  pt: { up: "A cortina abre em", starting: "Hoje", brb: "Intervalo", ending: "Fim" },
};
const word = key => (lines[streamerz.lang.slice(0, 2)] || lines.en)[key];
const TAU = Math.PI * 2;

/** Hanging cloth, drawn once: folds as light and shade over the streamer's colour, a gold hem at the bottom. */
function cloth(parent, className, wide, tall, { folds = 9, scallops = 0, hem = 34, edge = 0 } = {}) {
  const canvas = add(parent, "canvas", className), ctx = canvas.getContext("2d");
  canvas.width = wide;
  canvas.height = tall;
  canvas.style.cssText = `width:${wide}px;height:${tall}px`;
  streamerz.onSettings(() => {
    const color = streamerz.settings.main || "#a3121f", gold = streamerz.settings.second || "#f0b93a";
    ctx.clearRect(0, 0, wide, tall);
    ctx.save();
    const outline = () => {
      ctx.beginPath();
      ctx.moveTo(0, 0); ctx.lineTo(wide, 0);
      if (scallops) {
        const step = wide / scallops;
        ctx.lineTo(wide, tall * .56);
        for (let i = scallops; i > 0; i--) ctx.quadraticCurveTo((i - .5) * step, tall * 1.42, (i - 1) * step, tall * .56);
      } else if (edge) {
        // The side that is pulled back by the rope.
        ctx.bezierCurveTo(wide * .98, tall * .34, wide * .62, tall * .52, wide * .4, tall * .66);
        ctx.bezierCurveTo(wide * .52, tall * .78, wide * .60, tall * .9, wide * .60, tall);
        ctx.lineTo(0, tall);
      } else { ctx.lineTo(wide, tall); ctx.lineTo(0, tall); }
      ctx.closePath();
    };
    outline();
    ctx.clip();
    ctx.fillStyle = color;
    ctx.fillRect(0, 0, wide, tall);
    for (let x = 0; x < wide; x += 2) {
      const at = x / wide * folds, wave = Math.sin(at * TAU) * .6 + Math.sin(at * TAU * 2.13 + 1) * .25 + Math.sin(at * TAU * .47) * .15;
      ctx.fillStyle = wave > 0 ? `rgba(255,190,150,${wave * .30})` : `rgba(18,0,8,${-wave * .72})`;
      if (edge) {
        // Folds lean to the rope and open again below it.
        const pull = u => u < .66 ? 1 - .6 * Math.pow(u / .66, 1.7) : .4 + .2 * Math.pow((u - .66) / .34, .8);
        ctx.beginPath();
        for (let y = 0; y <= tall; y += 24) ctx.lineTo(x * pull(y / tall), y);
        for (let y = tall; y >= 0; y -= 24) ctx.lineTo((x + 2.6) * pull(y / tall), y);
        ctx.fill();
      } else ctx.fillRect(x, 0, 2, tall);
    }
    const shade = ctx.createLinearGradient(0, 0, 0, tall);
    shade.addColorStop(0, "#1a0008b0"); shade.addColorStop(.3, "#1a000800"); shade.addColorStop(1, "#1a000877");
    ctx.fillStyle = shade;
    ctx.fillRect(0, 0, wide, tall);
    // Fringe.
    ctx.strokeStyle = gold;
    if (scallops) { outline(); ctx.lineWidth = hem * 2; ctx.stroke(); outline(); ctx.lineWidth = 5; ctx.strokeStyle = "#5a2c0088"; ctx.setLineDash([3, 6]); ctx.lineWidth = hem * 1.6; ctx.stroke(); ctx.setLineDash([]); }
    else {
      ctx.fillStyle = gold; ctx.fillRect(0, tall - hem, wide, hem);
      ctx.fillStyle = "#5a2c0066"; for (let x = 0; x < wide; x += 8) ctx.fillRect(x, tall - hem * .8, 3, hem);
      ctx.fillStyle = "#fff3"; ctx.fillRect(0, tall - hem, wide, 5);
    }
    ctx.restore();
  });
  return canvas;
}
/** Bulbs around a sign, every other one lit in turn. */
function bulbs(parent, wide, tall, step = 46) {
  const canvas = add(parent, "canvas", "bulbs"), other = add(parent, "canvas", "bulbs other");
  [canvas, other].forEach((each, half) => {
    each.width = wide;
    each.height = tall;
    each.style.cssText = `width:${wide}px;height:${tall}px`;
    const ctx = each.getContext("2d"), across = Math.round((wide - 40) / step), down = Math.round((tall - 40) / step), spots = [];
    for (let i = 0; i < across; i++) spots.push([20 + i * (wide - 40) / across, 20], [wide - 20 - i * (wide - 40) / across, tall - 20]);
    for (let i = 0; i < down; i++) spots.push([wide - 20, 20 + i * (tall - 40) / down], [20, tall - 20 - i * (tall - 40) / down]);
    spots.forEach(([x, y], i) => {
      if ((i >> 1) % 2 !== half) return;
      const glow = ctx.createRadialGradient(x, y, 0, x, y, 20);
      [[0, "#fffef2"], [.36, "#ffe9a0"], [.46, "#ffc94a88"], [1, "#ffb02000"]].forEach(([at, color]) => glow.addColorStop(at, color));
      ctx.fillStyle = glow;
      ctx.fillRect(x - 20, y - 20, 40, 40);
    });
  });
}
function plate(parent, className) {
  const el = add(parent, "div", "plate " + className), who = add(el, "strong", "one"), social = add(el, "address");
  return { who, social };
}
// The rail the big curtain hangs from, and the cloth in front of it.
const valance = parent => cloth(parent, "valance", width, vertical ? 230 : 170, { folds: vertical ? 16 : 30, scallops: vertical ? 4 : 7, hem: 11 });

set({
  background() {
    add(stage, "div", "house");
    for (const side of ["left", "right"]) cloth(stage, "closed " + side, width / 2 + 20, height, { folds: vertical ? 7 : 12, hem: 40 });
    add(stage, "div", "pool");
  },
  hero(page) {
    valance(stage);
    const wide = vertical ? 900 : 1240, tall = vertical ? 620 : 470;
    const sign = add(stage, "div", "marquee " + page);
    sign.style.cssText = `width:${wide}px;height:${tall}px`;
    bulbs(sign, wide, tall);
    const face = add(sign, "div", "face"), small = add(face, "small"), title = add(face, "h1"), line = add(face, "p");
    let clock = null;
    if (page === "starting") { const box = add(stage, "div", "until"); add(box, "span", "", word("up")); clock = add(box, "time"); }
    const { who, social } = plate(stage, "low");
    return { title, line, clock, who, social, ready: () => { small.textContent = word(page); fit(title, vertical ? 170 : 176, 60); } };
  },
  frame(box, { corner }) {
    if (corner) {
      // A small stage of its own.
      box.classList.add("corner");
      const w = Math.round(box.offsetWidth || 432), h = Math.round(box.offsetHeight || 243);
      cloth(box, "drape", Math.round(w * .2), h + 14, { folds: 3, edge: 1, hem: 8 });
      cloth(box, "drape other", Math.round(w * .2), h + 14, { folds: 3, edge: 1, hem: 8 });
      cloth(box, "top", w + 28, 52, { folds: 14, scallops: 5, hem: 4 });
      return plate(box, "tag");
    }
    const sides = vertical ? 210 : 330;
    for (const side of ["left", "right"]) {
      const drape = add(stage, "div", "side " + side);
      cloth(drape, "", sides, height, { folds: 6, edge: 1 });
      add(drape, "i", "rope");
    }
    valance(stage);
    return plate(stage, "stagename");
  },
  labels(items) {
    // The boards under the stage's edge.
    const row = add(stage, "div", "bill"), names = {};
    for (const { kind, title } of items) {
      const cell = add(row, "div");
      add(cell, "small", "one", title);
      names[kind] = add(cell, "b", "one");
    }
    return names;
  },
  sound({ kind, amount }, { tone, noise }) {
    // A drum roll, the cymbal, a chord from the pit, and the house applauds for as long as they deserve.
    for (let i = 0; i < 22; i++) noise({ at: i * .042, long: .06, from: 320, to: 240, width: .9, level: .1 + i * .012 });
    noise({ at: .95, long: 1.5, from: 7800, to: 5200, width: .5, level: .3 });
    [196, 294, 392, 494, 587, 784].forEach((from, i) => tone({ at: .95 + i * .012, from, long: 1.7, level: .16, type: "triangle", attack: .02 }));
    const claps = kind === "raid" ? 190 : amount > 9 ? 130 : 70;
    for (let i = 0; i < claps; i++) noise({ at: 1.25 + Math.pow(i / claps, .8) * (kind === "raid" ? 4 : 2.6), long: .035, from: 900 + i * 397 % 1500, width: 1.6, level: .1 + i * 71 % 9 / 90 });
  },
  alert({ title, user, message, kind }) {
    const show = add(stage, "div", "show");
    add(show, "div", "dim");
    for (const side of ["left", "right"]) cloth(show, "wing " + side, vertical ? 280 : 480, height, { folds: vertical ? 4 : 6, hem: 36 });
    const wide = vertical ? 960 : 1020, tall = vertical ? 440 : 330, hung = add(show, "div", "hung");
    hung.style.cssText = `width:${wide}px;height:${tall}px`;
    add(hung, "i", "line"); add(hung, "i", "line");
    bulbs(hung, wide, tall, 42);
    const face = add(hung, "div", "face");
    add(face, "small", "one", title);
    const name = add(face, "div", "user" + (message ? " less" : ""), user);
    if (message) add(face, "p", "few", message);
    fit(name, vertical ? 170 : 150, 40);
    // Roses, for a while.
    for (let i = 0; i < (kind === "raid" ? 26 : 12); i++) {
      const rose = add(show, "b", "rose");
      rose.style.cssText = `--x:${(i * 61.8 + 7) % 100}%;--at:${(.9 + i * .13 % 2.4).toFixed(2)}s;--turn:${i * 97 % 360 - 180}deg`;
      rose.innerHTML = `<svg viewBox="0 0 60 130"><path d="M30 46Q24 90 34 128" fill="none" stroke="#2f7a3c" stroke-width="5"/><path d="M29 84q-24-4-24-22 22 2 24 22Z" fill="#3b9a4b"/><path d="M30 2Q58 10 54 36 46 58 30 58 14 58 6 36 2 10 30 2Z" fill="#d5162f"/><path d="M30 12q17 6 14 21-6 14-14 14t-14-14Q13 18 30 12Z" fill="#8f0a1f"/><path d="M30 20q9 4 7 12-3 7-7 7t-7-7q-2-8 7-12Z" fill="#ff5a6c"/></svg>`;
    }
    return ended(show, "leave");
  },
  // The front rows, from behind. Each line is said over the head of one of them, the newest at the right.
  most: vertical ? 3 : 5,
  chat() {
    const canvas = add(stage, "canvas", "rows"), ctx = canvas.getContext("2d"), tall = vertical ? 420 : 300, seat = vertical ? 330 : 312;
    canvas.width = width;
    canvas.height = tall;
    canvas.style.height = tall + "px";
    const dark = ctx.createLinearGradient(0, 0, 0, tall);
    dark.addColorStop(0, "#0c030600"); dark.addColorStop(.6, "#0c0306cc"); dark.addColorStop(1, "#0c0306");
    ctx.fillStyle = dark;
    ctx.fillRect(0, 0, width, tall);
    const head = (x, y, size, kind) => {
      ctx.beginPath();
      ctx.ellipse(x, y, 45 * size, 53 * size, 0, 0, TAU);
      ctx.roundRect(x - 100 * size, y + 62 * size, 200 * size, 300, 84 * size);
      ctx.rect(x - 20 * size, y + 30 * size, 40 * size, 50 * size);
      if (kind === 1) ctx.ellipse(x, y - 58 * size, 24 * size, 22 * size, 0, 0, TAU);
      if (kind === 2) for (const side of [-1, 1]) { ctx.moveTo(x + side * 12 * size, y - 46 * size); ctx.lineTo(x + side * 42 * size, y - 84 * size); ctx.lineTo(x + side * 46 * size, y - 20 * size); }
      if (kind === 3) ctx.roundRect(x - 60 * size, y - 44 * size, 120 * size, 98 * size, 48 * size);
      if (kind === 4) { ctx.roundRect(x - 78 * size, y - 40 * size, 156 * size, 15 * size, 8); ctx.roundRect(x - 44 * size, y - 92 * size, 88 * size, 70 * size, 14); }
      ctx.save(); ctx.shadowColor = "#ffab6e"; ctx.shadowOffsetY = -3; ctx.shadowBlur = 5; ctx.fill(); ctx.restore();
    };
    ctx.fillStyle = "#2a0d13";
    for (let i = -1; i < width / seat + 1; i++) head(width / 2 + (i - Math.floor(width / seat / 2)) * seat + seat / 2 + (i % 2 ? 14 : -10), tall * .42, .82, (i + 9) * 3 % 5);
    ctx.fillStyle = "#12060a";
    for (let i = -4; i < 5; i++) head(width / 2 + i * seat, tall * .58 + (i % 2 ? 6 : -4), 1.05, (i + 8) % 5);
    return add(stage, "div", "seats");
  },
});

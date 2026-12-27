// Inside a submarine. The camera is its round window, chat goes by outside another one, and whoever arrives is
// a contact on the sonar.
const lines = {
  en: { contact: "Contact", up: "Surfacing in", depth: "Depth", sonar: "Sonar" },
  pt: { contact: "Contato", up: "Subindo em", depth: "Fundo", sonar: "Sonar" },
};
const word = key => (lines[streamerz.lang.slice(0, 2)] || lines.en)[key];
const TAU = Math.PI * 2;
// The two holes in the wall: the camera, which fills the round one, and the sea.
const round = vertical ? { x: 540, y: 560, r: 372 } : { x: 650, y: 494, r: 366 };
const tallOne = vertical ? { x: 52, y: 1090, w: 976, h: 560, r: 130 } : { x: 1334, y: 92, w: 516, h: 802, r: 180 };

/** A fish cut out of paper: a body, a tail that swings, one eye. */
function fish(ctx, x, y, size, way, color, swing) {
  ctx.save();
  ctx.translate(x, y);
  ctx.scale(way * size, size);
  ctx.rotate(swing * .05);
  ctx.fillStyle = color;
  ctx.beginPath();
  ctx.moveTo(1, 0);
  ctx.bezierCurveTo(.62, -.44, -.2, -.46, -.72, -.05);
  ctx.quadraticCurveTo(-.95, -.12 + swing * .1, -1.3, -.4 + swing * .22);
  ctx.quadraticCurveTo(-1.1, swing * .16, -1.3, .4 + swing * .22);
  ctx.quadraticCurveTo(-.95, .12 + swing * .1, -.72, .05);
  ctx.bezierCurveTo(-.2, .46, .62, .44, 1, 0);
  ctx.fill();
  ctx.beginPath();
  ctx.moveTo(.2, -.3); ctx.quadraticCurveTo(-.12, -.72, -.46, -.62); ctx.quadraticCurveTo(-.36, -.4, -.3, -.24);
  ctx.fill();
  if (size > 14) {
    ctx.fillStyle = "#f7f3e3";
    ctx.beginPath(); ctx.arc(.62, -.1, .12, 0, TAU); ctx.fill();
    ctx.fillStyle = "#0a2530";
    ctx.beginPath(); ctx.arc(.65, -.1, .06, 0, TAU); ctx.fill();
  }
  ctx.restore();
}
function kelp(ctx, x, y, tall, sway, color) {
  ctx.strokeStyle = ctx.fillStyle = color;
  ctx.lineWidth = 9;
  ctx.lineCap = "round";
  ctx.beginPath();
  for (let i = 0; i <= 14; i++) {
    const up = i / 14, bend = Math.sin(up * 4 + sway) * 26 * up;
    ctx[i ? "lineTo" : "moveTo"](x + bend, y - up * tall);
  }
  ctx.stroke();
  for (let i = 2; i < 14; i++) {
    const up = i / 14, bend = Math.sin(up * 4 + sway) * 26 * up;
    ctx.beginPath();
    ctx.ellipse(x + bend + (i % 2 ? 24 : -24), y - up * tall - 8, 26, 8, (i % 2 ? -.5 : .5) + Math.sin(sway + i) * .1, 0, TAU);
    ctx.fill();
  }
}

function sea(open) {
  loop((ctx, t) => {
    const p = t / LOOP, water = ctx.createLinearGradient(0, 0, 0, height);
    [[0, "#3fb7b0"], [.35, "#14808a"], [.75, "#0b4a5f"], [1, "#062a3d"]].forEach(([at, color]) => water.addColorStop(at, color));
    ctx.fillStyle = water;
    ctx.fillRect(0, 0, width, height);
    // Light from the surface.
    for (let i = 0; i < 7; i++) {
      const x = width * (i + .5) / 7 + Math.sin((p + i * .3) * TAU) * 60, wide = 60 + i * 37 % 80;
      ctx.fillStyle = `rgba(200,255,240,${.05 + .035 * Math.sin((p * 2 + i * .21) * TAU)})`;
      ctx.beginPath();
      ctx.moveTo(x, -20); ctx.lineTo(x + wide, -20); ctx.lineTo(x + wide - 260, height); ctx.lineTo(x - wide - 320, height);
      ctx.fill();
    }
    // Hills far away, then what grows in front.
    [["#0c5165", .80, 46, 0], ["#083c50", .87, 34, 2]].forEach(([color, at, high, off]) => {
      ctx.fillStyle = color;
      ctx.beginPath();
      ctx.moveTo(0, height);
      for (let x = 0; x <= width; x += 40) ctx.lineTo(x, height * at + Math.sin(x / 210 + off) * high + Math.sin(x / 83 + off * 3) * high * .3);
      ctx.lineTo(width, height);
      ctx.fill();
    });
    // Shoals. Each crosses once in the twelve seconds, so the loop has no seam.
    const shoal = (many, y, size, way, color, off) => {
      const at = (p + off) % 1, x = way > 0 ? -400 + at * (width + 800) : width + 400 - at * (width + 800);
      for (let i = 0; i < many; i++) fish(ctx, x - way * (i * 61 % 330), y + Math.sin(i * 2.4) * size * 3.4 + Math.sin((p * 3 + i * .17) * TAU) * 9, size * (.8 + i % 3 * .15), way, color, Math.sin((p * 24 + i * .3) * TAU));
    };
    shoal(16, height * .30, 17, 1, "#0f6a78", .1);
    shoal(11, height * .55, 28, -1, "#0a5468", .55);
    shoal(4, height * (vertical ? .6 : .84), 50, 1, "#f2a33a", .4);
    shoal(3, height * .68, 62, -1, "#e8604c", .02);
    for (let i = 0; i < 9; i++) kelp(ctx, width * (i + .4) / 9 + i * 53 % 70, height + 10, height * (.16 + i * 7 % 5 * .035), (p + i * .13) * TAU, i % 2 ? "#0b5a4e" : "#0f6f58");
    // Bubbles.
    ctx.lineWidth = 2.5;
    for (let i = 0; i < 40; i++) {
      const life = (p * (1 + i % 2) + i * .618) % 1;
      ctx.strokeStyle = `rgba(220,255,250,${.55 * Math.sin(life * Math.PI)})`;
      ctx.beginPath();
      ctx.arc(i * 397 % width + Math.sin((life * 3 + i) * TAU) * 14, height * (1.03 - life * 1.06), 4 + i * 5 % 13, 0, TAU);
      ctx.stroke();
    }
  }, { fps: 30 });
}

// The wall between you and the water, drawn once: plates, seams, rivets, and a brass ring with bolts at each window.
function wall() {
  const canvas = add(stage, "canvas"), ctx = canvas.getContext("2d");
  canvas.width = width;
  canvas.height = height;
  const pill = ({ x, y, w, h, r }, out = 0) => { ctx.beginPath(); ctx.roundRect(x - out, y - out, w + out * 2, h + out * 2, r + out); };
  const ball = (x, y, r, light, dark) => {
    const g = ctx.createRadialGradient(x - r * .35, y - r * .4, r * .1, x, y, r);
    g.addColorStop(0, light);
    g.addColorStop(1, dark);
    ctx.fillStyle = "#0005";
    ctx.beginPath(); ctx.arc(x + r * .18, y + r * .3, r * 1.12, 0, TAU); ctx.fill();
    ctx.fillStyle = g;
    ctx.beginPath(); ctx.arc(x, y, r, 0, TAU); ctx.fill();
  };
  streamerz.onSettings(() => {
    const paint = streamerz.settings.main || "#e3a02c", brass = streamerz.settings.second || "#c98a3a";
    ctx.globalCompositeOperation = "source-over";
    ctx.fillStyle = paint;
    ctx.fillRect(0, 0, width, height);
    const shade = ctx.createLinearGradient(0, 0, 0, height);
    [[0, "#ffffff3a"], [.3, "#ffffff00"], [.62, "#00000012"], [1, "#00000066"]].forEach(([at, color]) => shade.addColorStop(at, color));
    ctx.fillStyle = shade;
    ctx.fillRect(0, 0, width, height);
    const seams = vertical ? [[[0, 1040], [1080, 1040]], [[540, 0], [540, 180]], [[0, 230], [1080, 230]], [[540, 1700], [540, 1920]]] : [[[0, 922], [1920, 922]], [[1176, 0], [1176, 922]], [[282, 0], [282, 922]], [[0, 74], [1920, 74]]];
    for (const [[x, y], [x2, y2]] of seams) {
      const flat = y === y2, off = flat ? [0, 3] : [3, 0];
      ctx.lineWidth = 5;
      ctx.strokeStyle = "#0000004d"; ctx.beginPath(); ctx.moveTo(x, y); ctx.lineTo(x2, y2); ctx.stroke();
      ctx.lineWidth = 2;
      ctx.strokeStyle = "#ffffff66"; ctx.beginPath(); ctx.moveTo(x + off[0], y + off[1]); ctx.lineTo(x2 + off[0], y2 + off[1]); ctx.stroke();
      const long = Math.hypot(x2 - x, y2 - y);
      ctx.save();
      for (let i = 30; i < long; i += 62) for (const side of [-17, 20]) ball(x + (x2 - x) * i / long + (flat ? 0 : side), y + (y2 - y) * i / long + (flat ? side : 0), 6.5, "#fff3d0", `color-mix(in oklab,${paint} 60%,#3a1d00)`);
      ctx.restore();
    }
    // Rings: a dark lip, brass, and the bolts.
    const ring = (path, bolts) => {
      const metal = ctx.createLinearGradient(0, 0, width * .5, height);
      [[0, "#fff0c0"], [.18, brass], [.42, "#ffe3a0"], [.6, brass], [1, `color-mix(in oklab,${brass} 55%,#2a1200)`]].forEach(([at, color]) => metal.addColorStop(at, color));
      ctx.save(); ctx.shadowColor = "#000a"; ctx.shadowBlur = 34; ctx.shadowOffsetY = 16; path(58); ctx.fillStyle = metal; ctx.fill(); ctx.restore();
      path(58); ctx.lineWidth = 4; ctx.strokeStyle = "#0000004d"; ctx.stroke();
      path(18); ctx.lineWidth = 5; ctx.strokeStyle = "#00000059"; ctx.stroke();
      path(12); ctx.lineWidth = 3; ctx.strokeStyle = "#fff6d999"; ctx.stroke();
      for (const [x, y] of bolts) { ball(x, y, 13, "#fff6da", "#7a4a16"); ctx.strokeStyle = "#0007"; ctx.lineWidth = 3; ctx.beginPath(); ctx.moveTo(x - 7, y - 4); ctx.lineTo(x + 7, y + 4); ctx.stroke(); }
      ctx.globalCompositeOperation = "destination-out"; path(0); ctx.fillStyle = "#000"; ctx.fill(); ctx.globalCompositeOperation = "source-over";
      // Thick glass: darker at its edge, one light across it.
      ctx.save(); path(0); ctx.clip();
      ctx.lineWidth = 46; ctx.strokeStyle = "#04182066"; path(0); ctx.stroke();
      ctx.lineWidth = 16; ctx.strokeStyle = "#041820aa"; path(0); ctx.stroke();
      ctx.restore();
    };
    ring(out => { ctx.beginPath(); ctx.arc(round.x, round.y, round.r + out, 0, TAU); }, [...Array(12)].map((_, i) => [round.x + Math.sin((i + .5) / 12 * TAU) * (round.r + 38), round.y - Math.cos((i + .5) / 12 * TAU) * (round.r + 38)]));
    const { x, y, w, h, r } = tallOne, k = (r + 38) * .7071, corners = [[x + r - k, y + r - k], [x + w - r + k, y + r - k], [x + r - k, y + h - r + k], [x + w - r + k, y + h - r + k]];
    const sides = vertical ? [[x + w * .3, y - 38], [x + w * .7, y - 38], [x + w * .3, y + h + 38], [x + w * .7, y + h + 38]] : [[x + w / 2, y - 38], [x + w / 2, y + h + 38], [x - 38, y + h * .36], [x - 38, y + h * .64], [x + w + 38, y + h * .36], [x + w + 38, y + h * .64]];
    ring(out => pill(tallOne, out), [...corners, ...sides]);
    ctx.strokeStyle = "#ffffff30"; ctx.lineWidth = 16; ctx.lineCap = "round";
    ctx.beginPath(); ctx.arc(round.x, round.y, round.r - 44, TAU * .56, TAU * .68); ctx.stroke();
    ctx.beginPath(); ctx.arc(round.x, round.y, round.r - 44, TAU * .70, TAU * .72); ctx.stroke();
  });
}

function dial(parent, name, className) {
  const el = add(parent, "div", "dial " + className);
  const ticks = [...Array(11)].map((_, i) => `<path d="M100 18v${i % 5 ? 12 : 22}" transform="rotate(${i * 27 - 135} 100 100)"/>`).join("");
  el.innerHTML = `<svg viewBox="0 0 200 200">${ticks}<path class="needle" d="M95 108L100 30L105 108Z"/><circle class="hub" cx="100" cy="100" r="11"/></svg>`;
  const label = add(el, "span");
  streamerz.onSettings(() => { label.textContent = word(name); });
}
function scope(parent, className = "") {
  const el = add(parent, "div", "scope " + className);
  add(el, "div", "beam");
  return el;
}

set({
  background: sea,
  hero(page) {
    const sub = add(stage, "div", "sub");
    // The boat itself, and the light it carries.
    sub.innerHTML = `<svg viewBox="-520 -260 1240 560"><defs><linearGradient id="beam" x1="1" x2="0"><stop offset="0" stop-color="#fff4b8" stop-opacity=".75"/><stop offset="1" stop-color="#fff4b8" stop-opacity="0"/></linearGradient></defs>
      <path fill="url(#beam)" d="M96 38L-520 -150V290L96 92Z"/>
      <g class="screw"><ellipse cx="664" cy="66" rx="13" ry="78"/></g><path class="dark" d="M560 30l84 20v32l-84 20Z"/>
      <path class="hull" d="M250 -78h200q24 0 24 24v48H226v-48q0-24 24-24Z"/><path class="pipe" d="M392 -78v-82q0-30-30-30h-34"/><path class="dark" d="M306 -206h26v32h-26Z"/>
      <rect class="hull" x="80" y="-20" width="520" height="190" rx="95"/><path class="belly" d="M86 96Q100 170 175 170H505Q580 170 594 96Z"/><path class="fin" d="M470 150l120 74v-92Z"/>
      <circle class="lamp" cx="98" cy="66" r="26"/>${[210, 330, 450].map(x => `<circle class="ring" cx="${x}" cy="62" r="44"/><circle class="glass" cx="${x}" cy="62" r="30"/><path class="shine" d="M${x - 17} 54a20 20 0 0 1 13-13"/>`).join("")}
      ${[...Array(15)].map((_, i) => `<circle class="rivet" cx="${140 + i * 29}" cy="4" r="4"/>`).join("")}</svg>`;
    const words = add(stage, "div", "words"), title = add(words, "h1"), line = add(words, "p");
    let clock = null;
    if (page === "starting") { const box = add(words, "div", "up"); add(box, "span", "", word("up")); clock = add(box, "time"); }
    const foot = add(words, "div", "brass"), who = add(foot, "strong", "one"), social = add(foot, "address");
    return { title, line, clock, who, social, ready: () => fit(title, vertical ? 190 : 200, 70) };
  },
  frame(box, { corner }) {
    if (corner) {
      box.classList.add("corner");
      add(box, "div", "rim");
    } else {
      wall();
      if (!vertical) { scope(stage, "small"); dial(stage, "depth", "one-dial"); }
    }
    const foot = add(corner ? box : stage, "div", "brass " + (corner ? "" : "under"));
    return { who: add(foot, "strong", "one"), social: add(foot, "address") };
  },
  labels(items) {
    const row = add(stage, "div", "row"), names = {};
    for (const { kind, title } of items) {
      const cell = add(row, "div", "brass");
      add(cell, "small", "one", title);
      names[kind] = add(cell, "b", "one");
    }
    return names;
  },
  sound({ kind, amount }, { tone, noise }) {
    // One ping and its echoes, the longer the more of them there are.
    const pings = kind === "raid" ? 4 : 2;
    for (let i = 0; i < pings; i++) for (let echo = 0; echo < 3; echo++) tone({ at: i * .75 + echo * .23, from: 1175, to: 1130, long: 1.3 - echo * .3, level: .42 / (1 + echo * 1.9), attack: .01 });
    noise({ at: .1, long: 2.2, from: 260, to: 700, width: .8, level: .12, attack: .8 });
    if (kind === "raid" || amount > 9) for (let i = 0; i < 26; i++) tone({ at: 1 + i * .06, from: 300 + i * 97 % 500, to: 900 + i * 61 % 600, long: .07, level: .1 });
  },
  alert({ title, user, message, amount, kind }) {
    const scene = add(stage, "div", "seen"), screen = scope(scene, "big");
    add(scene, "i", "alarm"); add(scene, "i", "alarm");
    // Each contact lights up when the beam goes over it, and they all come closer.
    const many = Math.min(46, Math.max(1, amount || (kind === "raid" ? 20 : 1)));
    for (let i = 0; i < many; i++) {
      const turn = (i * .618 + .1) % 1, far = many === 1 ? 33 : 22 + i * .755 % 1 * 23;
      const dot = add(screen, "u");
      dot.style.cssText = `--x:${(50 + Math.sin(turn * TAU) * far).toFixed(1)}%;--y:${(50 - Math.cos(turn * TAU) * far).toFixed(1)}%;--at:${(turn * 2.4).toFixed(2)}s`;
    }
    const text = add(screen, "div", "text");
    add(text, "small", "one", title);
    const name = add(text, "div", "user", user);
    if (message) add(text, "p", "few", message);
    fit(name, vertical ? 120 : 108, 34);
    return ended(scene, "gone");
  },
  chat() { return add(add(stage, "div", "outside"), "div", "lines"); },
});

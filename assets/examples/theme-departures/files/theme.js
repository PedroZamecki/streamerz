// A station hall. Everything that happens is announced on a split-flap board, flap by flap, and chat buys tickets.
const lines = {
  en: { head: ["Arriving", "Passenger", "Platform"], kinds: { Follower: "Follower", Subscriber: "Subscriber", Cheerer: "Bits", Donator: "Tip" }, tickets: "Tickets, please",
    trips: [["Good mood", "On time"], ["One last game", "Delayed"], ["Going to bed", "Cancelled"], ["Drinking water", "Boarding"]], leaves: "Departs in", aboard: "Welcome aboard" },
  pt: { head: ["Chegando", "Passageiro", "Plataforma"], kinds: { Follower: "Seguidor", Subscriber: "Inscrito", Cheerer: "Bits", Donator: "Doação" }, tickets: "Bilhetes, por favor",
    trips: [["Bom humor", "No horário"], ["Última partida", "Atrasado"], ["Ir dormir", "Cancelado"], ["Beber água", "Embarque"]], leaves: "Sai em", aboard: "Boa viagem" },
};
const word = key => (lines[streamerz.lang.slice(0, 2)] || lines.en)[key];
const DRUM = "ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789:.!?-";
const WHITE = "#f4f0e6";

/** A board of flaps as wide as `wide`. show(rows) turns every flap that changes; nothing is drawn while none turns. */
function board(parent, { cols, rows, wide, tall, gap = 8, className = "" }) {
  const canvas = add(parent, "canvas", "flaps " + className), ctx = canvas.getContext("2d");
  const step = wide / cols, w = step - 4, h = tall, cells = [], drawn = new Map();
  canvas.width = wide;
  canvas.height = rows * (h + gap) - gap;
  canvas.style.cssText = `width:${wide}px;height:${canvas.height}px`;
  // Each letter is drawn once on a flap of its own, and cut in halves from there.
  function flap(sign, color) {
    const key = sign + color;
    if (drawn.has(key)) return drawn.get(key);
    const one = document.createElement("canvas"), c = one.getContext("2d");
    one.width = w;
    one.height = h;
    const shine = c.createLinearGradient(0, 0, 0, h);
    [[0, "#2b2e33"], [.49, "#1f2125"], [.5, "#26292e"], [1, "#191b1e"]].forEach(([at, tone]) => shine.addColorStop(at, tone));
    c.fillStyle = shine;
    c.beginPath();
    c.roundRect(0, 0, w, h, Math.min(8, w * .12));
    c.fill();
    c.fillStyle = color;
    c.font = `600 ${h * .86}px "${streamerz.settings.display || "Barlow Condensed"}"`;
    c.textAlign = "center";
    const { actualBoundingBoxAscent: up } = c.measureText("H"), long = c.measureText(sign).width;
    c.translate(w / 2, h / 2 + up / 2);
    if (long > w * .92) c.scale(w * .92 / long, 1);
    c.fillText(sign, 0, 0);
    c.resetTransform();
    c.fillStyle = "#0009";
    c.fillRect(0, h / 2 - 1.5, w, 3);
    if (drawn.size > 600) drawn.clear();
    drawn.set(key, one);
    return one;
  }
  for (let i = 0; i < cols * rows; i++) cells.push({ now: [" ", WHITE], line: [], from: 0 });
  const half = (picture, x, y, low, part) => ctx.drawImage(picture, 0, low ? h / 2 : 0, w, h / 2, x, low ? y + h / 2 : y + h / 2 * (1 - part), w, h / 2 * part);
  function paint(i, part) {
    const one = cells[i], x = i % cols * step + 2, y = Math.floor(i / cols) * (h + gap), now = flap(...one.now), next = one.line.length ? flap(...one.line[0]) : now;
    ctx.clearRect(x - 1, y, w + 2, h);
    half(next, x, y, false, 1);
    half(now, x, y, true, 1);
    if (part === null) return;
    if (part < .5) half(now, x, y, false, 1 - part * 2);
    else half(next, x, y, true, part * 2 - 1);
  }
  const TURN = 62;
  let frame = 0;
  function tick(time) {
    frame = 0;
    let busy = false;
    cells.forEach((one, i) => {
      if (!one.line.length) return;
      busy = true;
      while (one.line.length && time - one.from >= TURN) { one.now = one.line.shift(); one.from += TURN; }
      paint(i, one.line.length ? Math.max(0, (time - one.from) / TURN) : null);
    });
    if (busy) frame = requestAnimationFrame(tick);
  }
  let last = [];
  function show(text) {
    last = text;
    // What the flaps say, for who can't see them.
    canvas.textContent = text.map(row => row.map(part => part.text).join(" ")).join(" ").trim();
    const start = performance.now();
    for (let row = 0; row < rows; row++) {
      const signs = (text[row] ?? []).flatMap(({ text: part, long = [...part].length, color = WHITE, right }) => {
        const line = [...String(part).toUpperCase()].slice(0, long), blank = Array(long - line.length).fill(" ");
        return (right ? [...blank, ...line] : [...line, ...blank]).map(sign => [sign, color]);
      });
      for (let col = 0; col < cols; col++) {
        const i = row * cols + col, one = cells[i], goal = signs[col] ?? [" ", WHITE], end = one.line.at(-1) ?? one.now;
        if (end[0] === goal[0] && end[1] === goal[1]) continue;
        const turns = /\d/.test(goal[0]) && /\d/.test(end[0]) ? 0 : 3 + (i * 7 + row) % 9;
        one.line = [...Array.from({ length: turns }, (_, k) => [DRUM[(i * 5 + k * 11) % DRUM.length], goal[1]]), goal];
        one.from = start + col * 9 + row * 60;
      }
    }
    frame ||= requestAnimationFrame(tick);
  }
  const all = () => { drawn.clear(); cells.forEach((_, i) => paint(i, null)); };
  all();
  document.fonts.load(`600 40px "${streamerz.settings.display || "Barlow Condensed"}"`).then(all, () => {});
  return { canvas, show, again: () => show(last) };
}
const middle = (text, cols) => { const long = Math.min(cols, [...text].length), left = Math.floor((cols - long) / 2); return [{ text: "", long: left }, { text, long: cols - left }]; };
const amber = () => streamerz.settings.second || "#ffc21a";

// The steel box a board hangs in, with two lamps for announcements.
function cabinet(className) {
  const box = add(stage, "div", "cabinet " + className);
  add(box, "i", "lamp"); add(box, "i", "lamp");
  return box;
}
// It shows the time of the computer. The hands are turned by the page's own animations, not by a timer.
function clockface(parent) {
  const now = new Date(), day = now.getSeconds() + now.getMinutes() * 60 + now.getHours() % 12 * 3600;
  const ticks = [...Array(60)].map((_, i) => `<path d="M100 8v${i % 5 ? 7 : 22}" stroke-width="${i % 5 ? 3 : 7}" transform="rotate(${i * 6} 100 100)"/>`).join("");
  const el = add(parent, "div", "clockface");
  el.innerHTML = `<svg viewBox="0 0 200 200"><circle cx="100" cy="100" r="97"/>${ticks}<path class="h" d="M100 116V48" stroke-width="12"/><path class="m" d="M100 120V20" stroke-width="8"/><g class="s"><path d="M100 128V44" stroke-width="3.5"/><circle cx="100" cy="42" r="9"/></g></svg>`;
  for (const [hand, time] of [["h", 43200], ["m", 3600], ["s", 60]]) el.querySelector("." + hand).style.animation = `turn ${time}s linear ${-(day % time)}s infinite`;
}
function plate(parent) {
  const el = add(parent, "div", "enamel");
  return { who: add(el, "strong", "one"), social: add(el, "address") };
}

const COLS = vertical ? 22 : 40, WIDE = vertical ? 968 : 1760;
set({
  background() {
    const wall = document.createElement("canvas"), c = wall.getContext("2d");
    wall.width = width;
    wall.height = height;
    const build = () => {
      c.fillStyle = streamerz.settings.main || "#1d3a36";
      c.fillRect(0, 0, width, height);
      // Glazed tiles, each a little different, with one dark row.
      for (let y = 0, row = 0; y < height; y += 46, row++) for (let x = row % 2 ? -52 : 0; x < width; x += 104) {
        const dice = (x * 13 + row * 37 + x * row) % 17;
        c.fillStyle = row % 9 === 8 ? "#0006" : dice < 5 ? "#ffffff0d" : dice < 9 ? "#0000001a" : "#ffffff05";
        c.fillRect(x + 2, y + 2, 100, 42);
        c.fillStyle = "#ffffff12";
        c.fillRect(x + 4, y + 4, 96, 3);
        c.fillStyle = "#00000038";
        c.fillRect(x + 102, y, 2, 46);
        c.fillRect(x, y + 44, 104, 2);
      }
    };
    // A train goes by somewhere behind you, and the light of its windows runs over the tiles.
    loop((ctx, t) => {
      ctx.globalCompositeOperation = "source-over";
      ctx.drawImage(wall, 0, 0);
      const shade = ctx.createRadialGradient(width / 2, height * .3, 100, width / 2, height * .45, Math.hypot(width, height) * .6);
      shade.addColorStop(0, "#0000");
      shade.addColorStop(1, "#000000b8");
      ctx.fillStyle = shade;
      ctx.fillRect(0, 0, width, height);
      ctx.globalCompositeOperation = "lighter";
      const pass = (t - 3) / 5;
      if (pass < 0 || pass > 1) return;
      ctx.fillStyle = "#ffd98a14";
      for (let i = 0; i < 9; i++) {
        const x = width * 1.2 - pass * (width * 1.4 + 3600) + i * 420;
        ctx.beginPath();
        ctx.moveTo(x, 0); ctx.lineTo(x + 300, 0); ctx.lineTo(x + 130, height); ctx.lineTo(x - 170, height);
        ctx.fill();
      }
    }, { fps: 30 });
    streamerz.onSettings(build);
  },
  hero(page) {
    const box = cabinet("grand"), long = vertical ? 11 : 17, wide = vertical ? 940 : 1720;
    const title = board(box, { cols: long, rows: vertical ? 3 : 1, wide, tall: vertical ? 128 : 172 });
    const list = board(box, { cols: vertical ? 20 : 40, rows: vertical ? 8 : 5, wide, tall: 58, className: "list" });
    const foot = add(stage, "div", "foot"), sign = plate(foot);
    let left = null, clock = null;
    if (page === "starting") {
      const small = cabinet("count");
      add(small, "span", "", word("leaves"));
      left = board(small, { cols: 5, rows: 1, wide: 460, tall: 128 });
      // The kit writes the time here, and the flaps follow it.
      clock = add(stage, "time", "unseen");
      new MutationObserver(() => left.show([[{ text: clock.textContent.padStart(5).slice(0, 5), long: 5, color: amber() }]])).observe(clock, { childList: true });
    }
    clockface(add(stage, "div", "hang"));
    const train = add(add(stage, "div", "track"), "div", "train");
    for (let i = 0; i < 4; i++) { const car = add(train, "div", "car"); for (let k = 0; k < 6; k++) add(car, "i", k % 3 === 1 ? "door" : ""); }
    const words = document.createElement("h1"), line = document.createElement("p");
    const ready = () => {
      const rows = [];
      let row = "";
      for (const one of words.textContent.split(/\s+/)) { if (vertical && row && (row + " " + one).length > long) { rows.push(row); row = one; } else row = row ? row + " " + one : one; }
      rows.push(row);
      title.show(rows.map(text => middle(text, long)));
      const now = new Date(), trips = word("trips");
      // The first line is the streamer's own.
      list.show([...vertical ? [] : [[{ text: "", long: 7 }, { text: line.textContent, long: 33 }]], ...trips.flatMap(([place, state], i) => {
        const time = new Date(now.getTime() + (i * 7 + 4) * 60000).toTimeString().slice(0, 5), color = i === 0 || i === 3 ? "#7ee08a" : i === 1 ? amber() : "#ff6b5e";
        return vertical ? [[{ text: time, long: 6, color: amber() }, { text: place, long: 14 }], [{ text: "", long: 6 }, { text: state, long: 14, color }]]
          : [[{ text: time, long: 7, color: amber() }, { text: place, long: 19 }, { text: String(i * 3 + 2), long: 4 }, { text: state, long: 10, color }]];
      })]);
    };
    return { title: words, line, clock, ...sign, ready };
  },
  frame(box, { corner }) {
    box.classList.toggle("corner", corner);
    add(add(box, "div", "gasket"), "i");
    if (!corner) clockface(box);
    return plate(box);
  },
  labels(items) {
    const box = cabinet("main"), head = add(box, "div", "head"), names = {};
    const flaps = board(box, { cols: COLS, rows: 4, wide: WIDE, tall: 58 });
    const write = () => {
      head.replaceChildren();
      for (const text of vertical ? word("head").slice(0, 2) : word("head")) add(head, "span", "", text);
      flaps.show(items.map(({ kind }, i) => vertical ? [{ text: word("kinds")[kind], long: 10, color: amber() }, { text: names[kind].textContent, long: 12 }]
        : [{ text: word("kinds")[kind], long: 13, color: amber() }, { text: names[kind].textContent, long: 25 }, { text: String([7, 3, 12, 9][i]), long: 2, right: true }]));
    };
    for (const { kind } of items) names[kind] = document.createElement("b");
    streamerz.onSettings(() => queueMicrotask(write));
    for (const kind in names) new MutationObserver(write).observe(names[kind], { childList: true });
    return names;
  },
  sound({ kind }, { tone, noise }) {
    // Flaps, first many and then a few, and the three notes before an announcement.
    for (let i = 0; i < 46; i++) noise({ at: (i / 46) ** 1.25 * 1.25, long: .022, from: 1700 + i * 677 % 1900, width: 2.2, level: .34 - i * .003 });
    const notes = kind === "raid" ? [523.25, 659.25, 783.99, 1046.5] : [783.99, 659.25, 523.25];
    notes.forEach((from, i) => { tone({ at: 1.35 + i * .34, from, long: 1.3, level: .3, attack: .012 }); tone({ at: 1.35 + i * .34, from: from * 2, long: .7, level: .07 }); });
  },
  async alert({ title, user, message }) {
    const box = cabinet("main call"), cols = Math.max(vertical ? 11 : 18, Math.min(26, [...user].length));
    const wait = ms => new Promise(done => setTimeout(done, ms));
    const top = board(box, { cols: COLS, rows: 1, wide: WIDE, tall: 58 }), name = board(box, { cols, rows: 1, wide: WIDE, tall: vertical ? 124 : 132 }), low = board(box, { cols: COLS, rows: 1, wide: WIDE, tall: 58 });
    await wait(120);
    top.show([middle(title, COLS)]);
    name.show([middle(user, cols).map(part => ({ ...part, color: amber() }))]);
    low.show([middle(message || word("aboard"), COLS)]);
    await wait(6600);
    for (const one of [top, name, low]) one.show([]);
    await wait(1100);
  },
  chat() {
    const page = add(stage, "div", "tickets"), head = add(page, "h2");
    streamerz.onSettings(() => { head.textContent = word("tickets"); });
    return add(page, "div", "lines");
  },
  line(row, line) {
    row.classList.add("ticket");
    row.style.setProperty("--paper", ["#f6e7c1", "#f3c9b4", "#cfe3c8", "#c9dcea"][[...String(line.userId || line.user)].reduce((n, c) => n + c.charCodeAt(0), 0) % 4]);
  },
});

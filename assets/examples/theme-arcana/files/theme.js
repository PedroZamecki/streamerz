// The cards are Pamela Colman Smith's drawings from 1909, in the public domain. CREDITS.txt says where they come from.
const TAU = Math.PI * 2;
const tone = name => getComputedStyle(stage).getPropertyValue("--" + name).trim();

function background() {
  const middle = vertical ? [540, 900] : [960, 540], R = vertical ? 700 : 760;
  let gold, deep, ground, wheel, rays;
  const sheet = (w, h, draw) => {
    const c = document.createElement("canvas");
    c.width = w;
    c.height = h;
    draw(c.getContext("2d"));
    return c;
  };
  const line = (ctx, ...points) => { ctx.beginPath(); points.forEach(([a, r], i) => ctx[i ? "lineTo" : "moveTo"](Math.sin(a) * r, -Math.cos(a) * r)); ctx.stroke(); };
  const ring = (ctx, r, w) => { ctx.lineWidth = w; ctx.beginPath(); ctx.arc(0, 0, r, 0, TAU); ctx.stroke(); };
  // An engraving of the sky. It looks the same after a twelfth of a turn, which is how far it goes in one loop.
  function engrave(ctx) {
    ctx.translate(R, R);
    ctx.strokeStyle = ctx.fillStyle = gold;
    for (const [r, w] of [[R - 4, 5], [R - 18, 2], [R - 74, 2], [R - 84, 4], [R * .56, 3], [R * .545, 1.5]]) ring(ctx, r, w);
    for (let i = 0; i < 360; i++) {
      const a = i / 360 * TAU;
      ctx.lineWidth = i % 30 ? 1.6 : 4;
      line(ctx, [a, R - 18], [a, R - (i % 30 ? i % 5 ? 34 : 52 : 84)]);
    }
    ctx.font = "56px 'Cinzel Decorative'";
    ctx.textAlign = "center";
    for (let i = 0; i < 12; i++) {
      const a = i / 12 * TAU;
      ctx.lineWidth = 2;
      line(ctx, [a, R * .56], [a, R - 84]);
      line(ctx, [a, R * .56], [a + TAU / 12 * 5, R * .56]);
      // A star with eight points in every house.
      ctx.save();
      ctx.rotate(a + TAU / 24);
      ctx.translate(0, -R + 132);
      ctx.beginPath();
      for (let k = 0; k < 16; k++) { const r = k % 2 ? 6 : k % 4 ? 17 : 34; ctx.lineTo(Math.sin(k / 16 * TAU) * r, -Math.cos(k / 16 * TAU) * r); }
      ctx.fill();
      ctx.restore();
    }
  }
  function moon(ctx, x, y, r, phase) {
    const lit = Math.cos(phase * TAU);
    ctx.lineWidth = 2.5;
    ctx.beginPath();
    ctx.arc(x, y, r, 0, TAU);
    ctx.stroke();
    ctx.beginPath();
    ctx.arc(x, y, r - 5, -TAU / 4, TAU / 4, phase % 1 > .5);
    ctx.ellipse(x, y, Math.abs(lit) * (r - 5), r - 5, 0, TAU / 4, -TAU / 4, (lit > 0) !== (phase % 1 > .5));
    ctx.fill();
  }
  const make = () => {
    gold = tone("second");
    deep = tone("main");
    ground = sheet(width, height, ctx => {
      const [x, y] = middle, g = ctx.createRadialGradient(x, y, 80, x, y, Math.hypot(width, height) * .58);
      canvas.style.color = `color-mix(in oklab,${deep} 78%,#7d9a86)`;
      g.addColorStop(0, getComputedStyle(canvas).color);
      g.addColorStop(.5, deep);
      canvas.style.color = `color-mix(in oklab,${deep} 45%,#000)`;
      g.addColorStop(1, getComputedStyle(canvas).color);
      ctx.fillStyle = g;
      ctx.fillRect(0, 0, width, height);
      // Velvet: short threads, lighter and darker.
      for (let i = 0; i < 9000; i++) {
        ctx.fillStyle = i % 2 ? "#ffffff07" : "#0000001c";
        ctx.fillRect(i * 7919 % width, i * 104729 % height, 1 + i % 2, 3 + i % 6);
      }
    });
    wheel = sheet(R * 2, R * 2, engrave);
    rays = sheet(R, R, ctx => {
      ctx.translate(R / 2, R / 2);
      ctx.strokeStyle = gold;
      ctx.lineJoin = "round";
      for (let i = 0; i < 24; i++) {
        const a = i / 24 * TAU, half = TAU / 24 * .36;
        ctx.lineWidth = 2.5;
        if (i % 2) for (const k of [-.5, 0, .5]) line(ctx, [a + k * half, R * .23], [a + k * half * .4, R * .37]);
        else line(ctx, [a - half, R * .215], [a, R * .46], [a + half, R * .215]);
      }
      ring(ctx, R * .2, 4);
      ring(ctx, R * .185, 1.5);
    });
  };
  const canvas = loop((ctx, t) => {
    if (!wheel) return;
    const [x, y] = middle, p = t / LOOP;
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    ctx.globalAlpha = 1;
    ctx.drawImage(ground, 0, 0);
    ctx.globalAlpha = .42;
    ctx.translate(x, y);
    ctx.save();
    ctx.rotate(p * TAU / 12);
    ctx.drawImage(wheel, -R, -R);
    ctx.restore();
    ctx.save();
    ctx.rotate(-p * TAU / 12);
    ctx.drawImage(rays, -R / 2, -R / 2);
    ctx.restore();
    // Twelve moons: each one is the next one's past, so the ring never jumps.
    ctx.strokeStyle = ctx.fillStyle = gold;
    ctx.globalAlpha = .6;
    for (let i = 0; i < 12; i++) {
      const a = (i - p) / 12 * TAU;
      moon(ctx, Math.sin(a) * R * .72, -Math.cos(a) * R * .72, 30, (i - p + 12) / 12 % 1);
    }
    // Sparks that rise from candles below.
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    for (let i = 0; i < 46; i++) {
      const life = (p * (1 + i % 2) + i * .618) % 1, sx = i * 397 % width + Math.sin((life * 2 + i) * TAU) * 22;
      ctx.globalAlpha = Math.sin(life * Math.PI) * (.5 + .3 * Math.sin((p * (9 + i % 5) + i * .3) * TAU));
      ctx.beginPath();
      ctx.arc(sx, height * (1.02 - life * .8), 1.4 + i % 3, 0, TAU);
      ctx.fill();
    }
    ctx.globalAlpha = 1;
  });
  streamerz.onSettings(make);
}

// The back of every card, drawn once: lozenges, an eye and two moons.
const back = `<svg viewBox="0 0 360 620" preserveAspectRatio="none"><defs><pattern id="loz" width="40" height="60" patternUnits="userSpaceOnUse"><path d="M20 0L40 30L20 60L0 30Z" fill="none" stroke-width="2"/><path d="M20 20L27 30L20 40L13 30Z" class="fill"/></pattern></defs>
  <rect x="14" y="14" width="332" height="592" rx="10"/><rect x="26" y="26" width="308" height="568" rx="4" fill="url(#loz)"/>
  <circle cx="180" cy="310" r="112" class="base"/><circle cx="180" cy="310" r="98"/><path d="M96 310Q180 232 264 310Q180 388 96 310Z"/><circle cx="180" cy="310" r="33"/><circle cx="180" cy="310" r="14" class="fill"/>
  ${[...Array(16)].map((_, i) => `<path d="M180 214v-24" transform="rotate(${i * 22.5} 180 310)"/>`).join("")}
  <path class="fill" d="M196 88a34 34 0 1 0 0 58a40 40 0 0 1 0-58ZM164 474a34 34 0 1 1 0 58a40 40 0 0 0 0-58Z"/></svg>`;
function card(parent, name) {
  const el = add(parent, "div", "tarot"), turn = add(el, "div", "turn");
  add(turn, "div", "back").innerHTML = back;
  add(turn, "img").src = name + ".webp";
  return el;
}
// Two gold lines with a fan of rays in each corner.
function gilded(el) {
  for (const at of ["tl", "tr", "bl", "br"]) {
    add(el, "span", "fan " + at).innerHTML = `<svg viewBox="0 0 100 100"><path d="M4 96V4H96M14 96V46A32 32 0 0 0 46 14H96"/>${[12, 28, 45, 62, 78].map(d =>
      `<path d="M${14 + Math.sin(d / 57.3) * 38} ${14 + Math.cos(d / 57.3) * 38}L${14 + Math.sin(d / 57.3) * (d === 45 ? 74 : 58)} ${14 + Math.cos(d / 57.3) * (d === 45 ? 74 : 58)}"/>`).join("")}<circle cx="14" cy="14" r="9"/></svg>`;
  }
  return el;
}

function reading(page) {
  const spread = add(stage, "div", "spread");
  const cards = { starting: ["six", "magician", "strength"], brb: ["cups", "hermit", "priestess"], ending: ["ace", "moon", "fool"] }[page];
  cards.forEach((name, i) => card(spread, name).classList.add(["past", "present", "future"][i]));
  const plate = gilded(add(stage, "div", "plate"));
  const title = add(plate, "h1"), line = add(plate, "p");
  const foot = add(plate, "div", "foot"), who = add(foot, "strong", "one"), social = add(foot, "address");
  const candle = add(stage, "div", "candle");
  candle.innerHTML = '<div class="wax"><i></i><b></b></div><div class="dish"></div>';
  const clock = add(stage, "time");
  if (page !== "starting") candle.remove();
  return { title, line, clock, who, social, left: part => candle.style.setProperty("--left", part.toFixed(3)),
    ready: () => { fit(title, vertical ? 118 : 132, 50); fit(line, 46, 28); } };
}

const drawn = { follow: "fool", sub: "empress", resub: "strength", member: "empress", giftsub: "six", giftbomb: "six", gift: "six", cheer: "magician",
  raid: "chariot", donation: "ace", superchat: "ace", supersticker: "cups", reward: "priestess" };

set({
  background,
  hero: reading,
  frame(box, { corner }) {
    if (corner) box.classList.add("corner");
    gilded(add(box, "div", "gilt"));
    if (!corner) add(box, "img", "raven").src = "raven.webp";
    const plate = add(box, "div", "name");
    return { who: add(plate, "strong", "one"), social: add(plate, "address") };
  },
  labels(items) {
    const row = add(stage, "div", "row"), names = {};
    for (const { kind, title } of items) {
      const cell = add(row, "div");
      card(cell, { Follower: "fool", Subscriber: "empress", Cheerer: "magician", Donator: "ace" }[kind]);
      add(cell, "small", "one", title);
      names[kind] = add(cell, "b", "one");
    }
    return names;
  },
  alert({ title, user, kind, message }) {
    const omen = add(stage, "div", "omen"), scroll = gilded(add(omen, "div", "scroll"));
    card(omen, drawn[kind] || "wands");
    add(scroll, "small", "one", title);
    const name = add(scroll, "div", "one user", user);
    if (message) add(scroll, "p", "", message);
    for (let i = 0; i < 18; i++) add(omen, "i", "spark").style.cssText = `--x:${Math.round(Math.sin(i * 1.7) * (140 + i * 9))}px;--y:${Math.round(-120 - i * 37 % 190)}px;animation-delay:${1 + i * .03}s`;
    fit(name, 112, 46);
    return ended(omen, "gone");
  },
  chat() {
    const book = gilded(add(stage, "div", "book")), head = add(book, "h2");
    streamerz.onSettings(() => { head.textContent = say("chat"); });
    return add(book, "div", "lines");
  },
});

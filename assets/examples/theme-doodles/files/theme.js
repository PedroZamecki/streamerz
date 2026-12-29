// The doodles are Phosphor icons (MIT) drawn again with a wobbly hand and hatching (rough.js, MIT).
let drawings;
const NS = "http://www.w3.org/2000/svg";
function doodle(parent, name, { sticker = false, boil = false } = {}) {
  const d = drawings[name] || drawings.heart;
  const svg = document.createElementNS(NS, "svg");
  svg.setAttribute("viewBox", "0 0 256 256");
  svg.setAttribute("class", "doodle" + (boil ? " boil" : ""));
  for (const part of sticker ? ["edge", "area", "hatch", "ink"] : ["area", "hatch", "ink"]) {
    const path = document.createElementNS(NS, "path");
    path.setAttribute("class", part);
    path.setAttribute("d", d[part === "edge" ? "ink" : part]);
    svg.append(path);
  }
  parent.append(svg);
  return svg;
}
// Three slightly different shakes of the same line, shown in turns.
function shakes() {
  const svg = add(document.body, "div");
  svg.innerHTML = '<svg width="0" height="0" style="position:absolute">' + [0, 1, 2].map(n =>
    `<filter id="boil${n}" x="-10%" y="-10%" width="120%" height="120%"><feTurbulence baseFrequency=".018" numOctaves="2" seed="${n + 3}"/>
     <feDisplacementMap in="SourceGraphic" scale="9" xChannelSelector="R" yChannelSelector="G"/></filter>`).join("") + "</svg>";
}
function panel(className, title) {
  const box = add(stage, "div", "window " + className);
  const bar = add(box, "div", "bar");
  const label = add(bar, "b", "one", title);
  for (let i = 0; i < 3; i++) add(bar, "i");
  return { box, label, pane: add(box, "div", "pane") };
}
const favourites = () => {
  const picked = (streamerz.settings.doodles || []).map(row => row.drawing).filter(n => drawings[n]);
  return picked.length ? picked : ["heart", "star"];
};

function background() {
  let tile, inverse;
  const canvas = loop((ctx, t) => tile && draw(ctx, t));
  const colour = c => { canvas.style.color = c; return getComputedStyle(canvas).color; };
  // One tile holds every favourite, scattered. The second colouring is the same drawing the other way round.
  function make(line, paper, fill) {
    const c = document.createElement("canvas");
    c.width = 1080; c.height = 1080;
    const ctx = c.getContext("2d"), list = favourites();
    ctx.fillStyle = paper;
    ctx.fillRect(0, 0, 1080, 1080);
    for (let row = 0; row < 5; row++) for (let col = 0; col < 5; col++) {
      const n = row * 5 + col, d = drawings[list[(n * 7 + row) % list.length]];
      const x = col * 216 + (row % 2) * 108 + ((n * 37) % 26) - 13, y = row * 216 + ((n * 53) % 30) - 15;
      const turn = ((n * 29) % 44 - 22) * Math.PI / 180, size = .66 + ((n * 17) % 10) / 60;
      // Drawn again on the other side when it crosses an edge, so the tile has no seam.
      for (const dx of [0, -1080]) for (const dy of [0, -1080]) {
        ctx.save();
        ctx.translate(x + dx + 108, y + dy + 108);
        ctx.rotate(turn);
        ctx.scale(size, size);
        ctx.translate(-128, -128);
        if (fill) { ctx.fillStyle = fill; ctx.fill(new Path2D(d.area)); }
        ctx.strokeStyle = ctx.fillStyle = line;
        ctx.lineCap = "round";
        ctx.lineWidth = 3.6;
        ctx.stroke(new Path2D(d.hatch));
        ctx.fill(new Path2D(d.ink));
        ctx.restore();
      }
    }
    return c;
  }
  streamerz.onSettings(() => {
    tile = make(colour("color-mix(in oklab,var(--main) 34%,white)"), colour("color-mix(in oklab,var(--main) 7%,white)"));
    inverse = make(colour("color-mix(in oklab,var(--main) 56%,white)"), colour("color-mix(in oklab,var(--main) 78%,white)"));
  });
  function cover(ctx, image, t) {
    const x = -t / LOOP * 1080, y = -t / LOOP * 1080;
    for (let i = x; i < width; i += 1080) for (let j = y; j < height; j += 1080) ctx.drawImage(image, i, j);
  }
  function draw(ctx, t) {
    cover(ctx, tile, t);
    // The other colouring comes in behind a wavy edge, from the side (from below on a tall canvas).
    ctx.save();
    ctx.beginPath();
    const long = vertical ? width : height, across = vertical ? height : width, at = across * .63;
    const wave = p => at + 62 * Math.sin((p / 540 + 2 * t / LOOP) * 2 * Math.PI) + 16 * Math.sin(t / LOOP * 4 * Math.PI);
    const point = (p, q) => vertical ? ctx.lineTo(p, q) : ctx.lineTo(q, p);
    for (let p = -10; p <= long + 10; p += 10) point(p, wave(p));
    point(long + 10, across + 10);
    point(-10, across + 10);
    ctx.closePath();
    ctx.save();
    ctx.clip();
    cover(ctx, inverse, t);
    ctx.restore();
    ctx.lineWidth = 14;
    ctx.strokeStyle = "#fff";
    ctx.stroke();
    ctx.restore();
  }
}

// The cat that waits with the viewers, until the streamer picks their own mascot: it waves, drinks or hugs a heart.
const poses = {
  starting: { front: "M326 404C400 384 446 312 440 232C437 192 388 190 383 230C379 280 356 318 306 340" },
  brb: { front: "", cup: true },
  ending: { front: "", heart: true },
};
function cat(parent, page) {
  const pose = poses[page], body = "M150 330C112 400 96 480 104 552C106 578 120 584 146 584H336C362 584 376 576 376 552C382 480 366 398 326 330Z";
  const head = "M96 128C88 84 88 44 102 26C112 16 146 40 172 66C212 56 262 56 304 66C330 40 364 16 374 26C388 44 388 86 380 128C406 176 408 232 384 276C352 330 296 346 238 346C180 346 124 330 92 276C68 232 70 176 96 128Z";
  const tail = "M366 540C430 548 462 500 446 446C438 420 408 428 412 454C418 486 404 502 368 494";
  const arms = pose.cup || pose.heart ? "M146 402C150 446 172 470 206 474M330 402C326 446 304 470 270 474" : "M150 410C146 470 152 520 168 552";
  const thing = pose.heart ? "M238 548C190 516 168 486 178 456C188 430 224 430 238 458C252 430 288 430 298 456C308 486 286 516 238 548Z"
    : pose.cup ? "M190 440H286C290 486 280 522 262 534H214C196 522 186 486 190 440ZM288 456C322 450 322 500 284 502" : "";
  const svg = doodle(parent, "heart", { boil: true });
  svg.setAttribute("viewBox", "50 -10 440 620");
  const line = d => `<path class="line" d="${d}"/>`, solid = (d, cls = "area") => d && `<path class="${cls}" d="${d}"/>`;
  const all = [tail, body, pose.front, head, thing].filter(Boolean);
  let lines = "";
  for (let i = -620; i < 480; i += 17) lines += `M${i} 620L${i + 620} 0`;
  svg.innerHTML = `<clipPath id="fur"><path d="${body}${tail}"/></clipPath><clipPath id="top"><path d="M96 128C88 84 88 44 102 26C112 16 146 40 172 66C212 56 262 56 304 66C330 40 364 16 374 26C388 44 388 86 380 128C330 176 150 176 96 128Z"/></clipPath>
    ${all.map(d => `<path class="edge" d="${d}"/>`).join("")}
    ${solid(tail)}${solid(body)}<path class="hatch" clip-path="url(#fur)" d="${lines}"/>${line(tail)}${line(body)}
    ${solid("M178 584C160 500 190 420 238 420C286 420 316 500 298 584Z")}
    ${solid(head)}<path class="hatch" clip-path="url(#top)" d="${lines}"/>${line(head)}${pose.front ? solid(pose.front) + line(pose.front) : ""}
    <g class="eyes"><path class="ink" d="M166 186C176 186 182 198 182 212C182 226 176 236 166 236C156 236 150 226 150 212C150 198 156 186 166 186ZM310 186C320 186 326 198 326 212C326 226 320 236 310 236C300 236 294 226 294 212C294 198 300 186 310 186Z"/>
    <path fill="#fff" d="M170 196a6 7 0 1 0 .1 0M314 196a6 7 0 1 0 .1 0"/></g>
    <path class="blush" d="M112 246h38v18h-38zM326 246h38v18h-38z"/>
    <path class="ink" d="M224 238H252L238 254Z"/>${line("M238 254C238 278 212 282 204 266M238 254C238 278 264 282 272 266")}
    ${thing ? `<path class="gift" d="${thing}"/>` + line(thing) : ""}${line(arms)}
    ${pose.cup ? line("M216 416C208 400 226 392 218 374M254 416C246 400 264 392 256 374") : ""}`;
}

const mascots = { starting: "mascot", brb: "mascotBreak", ending: "mascotEnd" };
function heroPage(page) {
  shakes();
  const { box, pane, label } = panel("hero", "");
  const title = add(pane, "h1", "puffy");
  const line = add(pane, "p", "one");
  const clock = add(pane, "time");
  const mascot = add(box, "div", "mascot");
  const pill = add(stage, "div", "pill who");
  streamerz.onSettings(s => {
    const own = s[mascots[page]] || s.mascot;
    mascot.replaceChildren();
    if (own) add(mascot, "img").src = own;
    else cat(mascot, page);
    pill.querySelector("svg")?.remove();
    pill.prepend(doodle(pill, favourites()[0]));
  });
  const who = add(pill, "strong", "one"), social = add(pill, "address");
  return { title, line, clock, who, social, ready() {
    label.textContent = streamerz.settings.channel || title.textContent;
    // A letter at a time, and never a word cut in two.
    let i = 0;
    title.replaceChildren(...title.textContent.split(" ").map(word => {
      const w = document.createElement("span");
      for (const letter of word) add(w, "em", "", letter).style.setProperty("--i", i++);
      return w;
    }));
    fit(title, vertical ? 150 : 176, 60);
  } };
}

function frameOf(box, { corner }) {
  if (corner) box.classList.add("corner");
  const cam = add(box, "div", "cam"), bar = add(cam, "div", "bar");
  add(bar, "b", "one", "");
  for (let i = 0; i < 3; i++) add(bar, "i");
  const list = favourites();
  doodle(box, list[1 % list.length], { sticker: true }).classList.add("sit", "left");
  doodle(box, list[2 % list.length], { sticker: true }).classList.add("sit", "right");
  const pill = add(box, "div", "pill plate");
  doodle(pill, list[0]);
  return { who: add(pill, "strong", "one"), social: add(pill, "address") };
}

const drawn = { follow: "heart", sub: "star", resub: "star", member: "star", giftsub: "gift", giftbomb: "gift", gift: "gift", cheer: "diamond",
  raid: "rocket", donation: "crown-simple", superchat: "crown-simple", supersticker: "smiley", reward: "sparkle" };

streamerz.waitFor((async () => {
  drawings = await (await fetch("doodles.json")).json();
  await set({
    background,
    hero: heroPage,
    frame: frameOf,
    labels(items) {
      const tray = add(stage, "div", "tray"), names = {};
      for (const { kind, title } of items) {
        const cell = add(tray, "div");
        doodle(cell, { Follower: "heart", Subscriber: "star", Cheerer: "diamond", Donator: "crown-simple" }[kind]);
        add(cell, "small", "one", title);
        names[kind] = add(cell, "b", "one");
      }
      return names;
    },
    alert({ title, user, kind, message }) {
      const icon = drawn[kind] || "sparkle", { box, pane } = panel("alert", title);
      for (let i = 0; i < 10; i++) {
        const bit = doodle(stage, i % 3 ? icon : favourites()[i % favourites().length]);
        bit.classList.add("confetti");
        const turn = (i / 10 + .03) * 2 * Math.PI;
        bit.style.cssText = `--x:${Math.round(Math.cos(turn) * 560)}px;--y:${Math.round(Math.sin(turn) * 260 + 60)}px;--r:${i * 47 - 200}deg`;
      }
      stage.append(box);
      const text = add(pane, "div");
      text.style.cssText = "flex:1;min-width:0";
      const name = add(text, "div", "user puffy one", user);
      if (message) add(text, "p", "", message);
      const big = doodle(pane, icon);
      big.classList.add("big");
      const cursor = add(stage, "img", "cursor");
      cursor.src = "cursor.svg";
      fit(name, 76, 34);
      return ended(cursor, "fade");
    },
    chat() {
      const { pane, label } = panel("talk", "");
      streamerz.onSettings(() => { label.textContent = say("chat"); });
      return pane;
    },
  });
})());

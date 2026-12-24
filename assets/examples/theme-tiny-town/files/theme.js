// A town made of Kenney's tiles (CC0): Tiny Town, Tiny Dungeon, Tiny Farm and Tiny City, one below the other in tiles.png.
const TAU = Math.PI * 2, T = 96;
const DUNGEON = 132, FARM = 264, CITY = 396;
const folk = [85, 99, 86, 98, 88, 84, 100, 112, 111, 87, 97].map(n => n + DUNGEON).concat([109, 108].map(n => n + FARM), 121 + CITY);
// The same viewer is always the same villager.
const villager = who => folk[[...String(who)].reduce((n, c) => (n * 31 + c.charCodeAt(0)) >>> 0, 7) % folk.length];

function tile(parent, n, size, className = "") {
  const el = add(parent, "i", "tile " + className);
  el.style.cssText = `width:${size}px;height:${size}px;background-size:${size * 12}px auto;background-position:${-(n % 12) * size}px ${-Math.floor(n / 12) * size}px`;
  return el;
}
function board(parent, className) {
  const el = add(parent, "div", "board " + className);
  for (const at of ["tl", "tr", "bl", "br"]) add(el, "u", at);
  return el;
}
function someone(parent, n, size, className = "") {
  const el = add(parent, "div", "someone " + className);
  tile(el, n, size);
  return el;
}

async function background() {
  const tiles = await picture("tiles.png"), cols = Math.ceil(width / T), rows = Math.ceil(height / T);
  const road = vertical ? 14 : 8, map = document.createElement("canvas"), lights = [];
  map.width = width;
  map.height = height;
  const put = (ctx, n, x, y) => ctx.drawImage(tiles, n % 12 * 16, Math.floor(n / 12) * 16, 16, 16, Math.round(x * T), Math.round(y * T), T, T);
  function build() {
    const ctx = map.getContext("2d");
    ctx.imageSmoothingEnabled = false;
    lights.length = 0;
    for (let y = 0; y < rows; y++) for (let x = 0; x < cols; x++) {
      const dice = (x * 7 + y * 13 + x * y * 5) % 23;
      put(ctx, y === road ? 13 : y === road + 1 ? 37 : dice === 4 ? 2 : dice % 3 ? 0 : 1, x, y);
    }
    const all = (list, n) => list.forEach(([x, y]) => put(ctx, n, x, y));
    const tall = (list, n) => list.forEach(([x, y]) => { put(ctx, n, x, y); put(ctx, n + 12, x, y + 1); });
    const house = (x, y, red) => {
      [red ? [52, 55, 54] : [48, 51, 50], red ? [64, 67, 66] : [60, 63, 62], red ? [76, 89, 79] : [72, 85, 75]].forEach((line, j) => line.forEach((n, i) => put(ctx, n, x + i, y + j)));
      put(ctx, 43, x + 1, y + 3);
      lights.push([x + 1.5, y + 2.6, 1.7]);
    };
    const lamp = (x, y) => { put(ctx, 86 + CITY, x, y); put(ctx, 98 + CITY, x, y + 1); lights.push([x + .5, y + .45, 2.6]); };
    if (vertical) {
      house(.3, .6, true); house(7.6, .2, false);
      tall([[4.2, .2], [5.6, 1.1], [10.2, 3.6], [-.2, 4.6], [10.3, 11.6], [-.3, 11.4], [8.4, 16.4], [1, 17.6]], 4);
      tall([[10.4, 17.2], [3.5, 16.6]], 3);
      all([[6.8, .6], [0, 8.6], [10.4, 8.4], [2.6, 18.6], [9.4, 18.8]], 28);
      all([[3.4, 3], [6, 18]], 5); all([[9.8, 16.4], [.2, 10.4]], 29); put(ctx, 83, 6.6, 12.9);
      lamp(1.4, 12.2); lamp(9, 12.2);
    } else {
      house(.1, 2.1, true); house(16.9, 1.6, false);
      tall([[2.6, .1], [-.3, -.4], [4.4, -.7], [15.8, .1], [18.8, -.4], [19.3, 5.2], [-.4, 6], [13.4, 9.7], [6.3, 9.8]], 4);
      tall([[1.2, -.3], [17.4, -.6], [18.3, 9.6]], 3);
      all([[6.8, -.2], [9.2, .1], [12.8, -.3], [2.4, 6.7], [17.2, 6.6], [3.4, 10.2], [10, 10.3]], 28);
      all([[11, .1], [16.4, 10.2]], 5); all([[8.2, .3], [1.3, 10.2]], 29); put(ctx, 92, .5, 6); put(ctx, 104, .5, 7);
      lamp(3, 5.9); lamp(16.3, 5.9);
    }
  }
  // Each one: what it is, from and to (in tiles), its row, when it starts. The ones that go across leave by one side and come in by the other.
  const far = width / T, y = road - .15;
  const across = [[folk[1], 1, 0, 0], [folk[5], -1, .9, .35], [folk[3], 1, .95, .55], [folk[11], -1, .1, .8]];
  const wander = vertical ? [[122 + FARM, 2.8, 4.6, 13], [122 + FARM, 5, 3.6, 17.4], [120 + FARM, 7.6, 9.4, 17.6], [121 + FARM, 5.4, 7, 16.3]]
    : [[122 + FARM, 3.4, 5.2, 7.2], [122 + FARM, 15.6, 14.4, 7.1], [120 + FARM, 11.4, 13, 10.1], [121 + FARM, 7.6, 9.2, 10.2]];
  loop((ctx, t) => {
    const p = t / LOOP, step = Math.floor(t * 5) % 2;
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    ctx.globalCompositeOperation = "source-over";
    ctx.imageSmoothingEnabled = false;
    ctx.drawImage(map, 0, 0);
    const walk = (n, x, row, left, moving) => {
      ctx.setTransform(left ? -1 : 1, 0, 0, 1, Math.round((x + (left ? 1 : 0)) * T / 6) * 6, 0);
      ctx.globalAlpha = .28;
      ctx.fillStyle = "#3f2631";
      ctx.fillRect(18, Math.round((row + .88) * T), 60, 12);
      ctx.globalAlpha = 1;
      put(ctx, n, 0, row - (moving && step ? .0625 : 0));
    };
    for (const [n, way, lane, phase] of across) {
      const at = (p + phase) % 1;
      walk(n, (way > 0 ? at : 1 - at) * (far + 2) - 1, y + lane, way < 0, true);
    }
    wander.forEach(([n, from, to, row], i) => {
      const at = (p + i * .27) % 1, go = Math.min(1, at * 3.4), come = Math.max(0, Math.min(1, (at - .55) * 3.4));
      walk(n, from + (to - from) * (go - come), row, (to < from) !== at > .55, (go < 1) || (come > 0 && come < 1));
    });
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    const time = streamerz.settings.time;
    if (time === "Dusk" || time === "Night") {
      ctx.globalCompositeOperation = "multiply";
      ctx.fillStyle = time === "Night" ? "#3d4b86" : "#f0a07c";
      ctx.fillRect(0, 0, width, height);
      ctx.globalCompositeOperation = "lighter";
      for (const [x, ly, r] of lights) {
        // Three flat rings, as a light is drawn with few pixels.
        for (const k of [1, .66, .36]) {
          ctx.fillStyle = time === "Night" ? "#ffb45a1e" : "#ffb45a12";
          ctx.beginPath();
          ctx.arc(x * T, ly * T, r * T * k * (1 + .02 * Math.sin((p * 24 + x) * TAU)), 0, TAU);
          ctx.fill();
        }
      }
      if (time === "Night") for (let i = 0; i < 26; i++) {
        const fx = i * 331 % width + Math.sin((p * (1 + i % 3) + i * .37) * TAU) * 60, fy = i * 197 % height + Math.cos((p * (1 + i % 2) + i * .21) * TAU) * 42;
        ctx.globalAlpha = Math.max(0, Math.sin((p * (3 + i % 4) + i * .13) * TAU));
        ctx.fillStyle = "#fff3a0";
        ctx.fillRect(Math.round(fx / 6) * 6, Math.round(fy / 6) * 6, 6, 6);
      }
      ctx.globalAlpha = 1;
    }
  }, { fps: 20 });
  streamerz.onSettings(build);
}

function square(page) {
  const sign = add(stage, "div", "sign");
  add(sign, "div", "post"); add(sign, "div", "post");
  const main = board(sign, "main"), title = add(main, "h1", "pixel");
  const names = board(sign, "names"), who = add(names, "strong", "one"), social = add(names, "address");
  const clock = page === "starting" ? add(board(sign, "clock"), "time") : null;
  const crowd = add(stage, "div", "crowd");
  const people = { starting: [97, 99, 84, 98, 112], brb: [85, 100, 120, 86], ending: [88, 99, 111, 87, 98, 100] }[page].map(n => n + DUNGEON);
  people.forEach((n, i) => { someone(crowd, n, 144, page === "brb" ? "rest" : "hop").style.setProperty("--i", i); });
  const line = add(add(crowd.children[vertical ? 2 : 1], "div", "bubble"), "p");
  return { title, line, clock, who, social, ready: () => fit(title, vertical ? 230 : 268, 80) };
}

const props = { follow: 0, sub: 97 + DUNGEON, resub: 87 + DUNGEON, member: 97 + DUNGEON, giftsub: 92 + DUNGEON, giftbomb: 92 + DUNGEON, gift: 92 + DUNGEON,
  cheer: 114 + DUNGEON, raid: 96 + DUNGEON, donation: 90 + DUNGEON, superchat: 90 + DUNGEON, supersticker: 122 + FARM, reward: 83 + FARM };

const theme = {
  background,
  hero: square,
  frame(box, { w, corner }) {
    if (corner) box.classList.add("corner");
    add(box, "div", "planks");
    if (!corner) {
      for (const [n, x] of [[5, -46], [29, 56], [28, w - 60], [5, w - 118]]) tile(box, n, 96, "plant").style.left = x + "px";
      const hen = add(box, "div", "hen");
      hen.style.setProperty("--way", w - 260 + "px");
      tile(hen, 122 + FARM, 72);
    }
    const names = board(box, "names");
    return { who: add(names, "strong", "one"), social: add(names, "address") };
  },
  labels(items) {
    const row = add(stage, "div", "row"), names = {};
    for (const { kind, title } of items) {
      const cell = board(row, "");
      tile(cell, { Follower: folk[1], Subscriber: 97 + DUNGEON, Cheerer: 114 + DUNGEON, Donator: 90 + DUNGEON }[kind], 96);
      add(cell, "small", "one", title);
      names[kind] = add(cell, "b", "one");
    }
    return names;
  },
  alert({ title, user, kind, message, amount }) {
    const scene = add(stage, "div", "news"), sign = board(scene, "banner");
    add(sign, "small", "one", title);
    const name = add(sign, "div", "pixel one user", user);
    if (message) add(sign, "p", "", message);
    // Two people carry the sign in. A raid or many gifts bring the whole town.
    const carry = props[kind] || villager(user);
    someone(scene, kind === "follow" ? villager(user) : folk[3], 144, "hop bearer left");
    someone(scene, carry, 144, "hop bearer right");
    const crowd = Math.min(22, amount || (kind === "raid" ? 14 : 0));
    for (let i = 0; i < crowd; i++) {
      const one = someone(scene, folk[(i * 5 + 2) % folk.length], 96, "march");
      one.style.cssText = `animation-delay:${.9 + i * .16}s;top:${(vertical ? 318 : 740) + i * 37 % 80}px`;
    }
    for (let i = 0; i < 22; i++) add(scene, "s").style.cssText = `--x:${Math.round(Math.sin(i * 2.4) * (180 + i * 19) / 12) * 12}px;--y:${Math.round((-60 - i * 53 % 190) / 12) * 12}px;background:var(--c${i % 4})`;
    fit(name, 134, 50);
    return ended(scene, "leave");
  },
  chat() {
    const wall = board(stage, "talk"), head = add(wall, "h2", "pixel");
    streamerz.onSettings(() => { head.textContent = say("chat"); });
    return add(wall, "div", "lines");
  },
  line(row, line) {
    row.classList.add("said");
    row.prepend(tile(row, villager(line.userId || line.user), vertical ? 80 : 64, "face"));
  },
  // One more page, for any scene: who talks in chat walks along the bottom and says it out loud.
  pages: {
    townsfolk() {
      // Each one has a stretch of the road, the one with most room first, so nobody stands on somebody else.
      const ground = add(stage, "div", "ground"), here = new Map(), spots = vertical ? 4 : 7;
      let last = 0;
      function spot() {
        const taken = Array(spots).fill(0);
        for (const one of here.values()) taken[one.spot]++;
        const least = Math.min(...taken), free = [...taken.keys()].filter(i => taken[i] === least);
        const room = i => Math.min(spots, ...[...here.values()].map(one => Math.abs(one.spot - i)));
        const most = Math.max(...free.map(room)), best = free.filter(i => room(i) === most);
        return best[Math.floor(Math.random() * best.length)];
      }
      function leave(id) {
        clearTimeout(here.get(id)?.timer);
        here.get(id)?.el.remove();
        here.delete(id);
      }
      streamerz.chat(line => {
        if (line.deleted) return;
        const id = line.platform + ":" + (line.userId || line.user);
        let one = here.get(id);
        if (!one) {
          if (here.size >= 16) leave(here.keys().next().value);
          one = { el: add(ground, "div", "walker"), spot: spot() };
          one.el.style.cssText = `--from:${Math.round(5 + one.spot * 90 / spots)}%;--time:${9 + Math.random() * 8}s`;
          someone(one.el, villager(line.userId || line.user), 120, "hop");
          add(one.el, "b", "one", line.user);
          here.set(id, one);
        }
        one.el.querySelector(".bubble")?.remove();
        one.el.style.zIndex = ++last; // who speaks now is in front
        const said = streamerz.line(line, { badges: false, name: false, platform: false });
        add(one.el, "div", "bubble").append(said);
        clearTimeout(one.timer);
        one.timer = setTimeout(leave, 60000, id);
        setTimeout(bubble => bubble.remove(), 8000, one.el.lastChild);
      }, { history: 0, removed({ platform, userId }) { if (userId) leave(platform + ":" + userId); } });
    },
  },
};
set(theme);

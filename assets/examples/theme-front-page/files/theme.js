// A newspaper that is printed while you stream. Everything is type, rules and lines: no pictures come with it.
const lines = {
  en: {
    price: "PRICE\nOne follow", edition: "Live edition", letters: "Letters to the editor", caption: "Our correspondent, live from the desk.", extra: "EXTRA!", next: "On the presses. Out in", said: "said chat.",
    follow: "{user} was seen pressing the heart late this evening. Neighbours say it was only a matter of time.",
    sub: "{user} has taken out a subscription. The editor read the letter twice, stood up, and cheered.",
    gift: "{user} walked in with presents for people they had never met. Witnesses describe the scene as very nice.",
    cheer: "It rained {amount} over the city last night. {user} was found under the cloud, smiling.",
    raid: "{user} came through the front door with {amount} people. There were not enough chairs. Nobody minded.",
    tip: "{user} left something on the counter and was gone before anyone could say thank you. Thank you.",
    reward: "{user} saved up for weeks and has finally spent it all, right here, on this.",
    news: ["Coffee found empty for the third time today", "Streamer promises one last game. Experts doubt it", "Keyboard survives another boss fight", "Chat asks for the cat. The cat has no comment"],
  },
  pt: {
    price: "PREÇO\nUm follow", edition: "Edição ao vivo", letters: "Cartas à redação", caption: "Nosso correspondente, ao vivo da mesa.", extra: "EXTRA!", next: "Na gráfica. Sai em", said: "disse o chat.",
    follow: "{user} foi visto apertando o coração hoje à noite. Vizinhos dizem que era só questão de tempo.",
    sub: "{user} fez uma assinatura. A redação leu a carta duas vezes, ficou de pé e aplaudiu.",
    gift: "{user} chegou com presentes para gente que nunca viu. Testemunhas descrevem a cena como muito bonita.",
    cheer: "Choveram {amount} na cidade ontem à noite. {user} estava embaixo da nuvem, sorrindo.",
    raid: "{user} entrou pela porta da frente com {amount} pessoas. Faltou cadeira. Ninguém ligou.",
    tip: "{user} deixou algo no balcão e saiu antes que alguém pudesse agradecer. Obrigado.",
    reward: "{user} juntou pontos por semanas e finalmente gastou tudo, bem aqui, nisto.",
    news: ["Café acaba pela terceira vez no dia", "Streamer promete a última partida. Especialistas duvidam", "Teclado sobrevive a mais um chefão", "Chat pede o gato. O gato não quis comentar"],
  },
};
const word = key => (lines[streamerz.lang.slice(0, 2)] || lines.en)[key];
const today = () => new Date().toLocaleDateString(streamerz.lang, { weekday: "long", day: "numeric", month: "long", year: "numeric" });

const shapes = {
  heart: "M100 172C40 128 18 96 18 66a40 40 0 0 1 82-14 40 40 0 0 1 82 14c0 30-22 62-82 106Z",
  star: "M100 14l25 56 61 6-46 41 13 60-53-31-53 31 13-60-46-41 61-6Z",
  gem: "M56 32h88l38 48-82 96L18 80ZM18 80h164M56 32l20 48 24 96 24-96 20-48M76 80l24-48 24 48",
  coin: "M100 18a82 82 0 1 0 0 164 82 82 0 0 0 0-164Zm0 20a62 62 0 1 1 0 124 62 62 0 0 1 0-124Zm-9 22v10c-15 3-24 12-24 25 0 17 14 22 28 26 13 3 19 6 19 12s-6 10-15 10-17-4-24-11l-12 14c7 8 17 12 28 14v11h17v-11c16-3 25-12 25-27 0-17-13-23-29-27-12-3-18-5-18-11 0-5 5-9 13-9s14 3 20 8l12-14c-6-6-14-9-23-11V60Z",
  gift: "M22 66h156v32H22ZM34 104h132v76H34ZM88 66h24v114H88ZM100 64C70 60 52 44 60 28s36-6 40 32c4-38 32-48 40-32s-10 32-40 36Z",
  crowd: "M100 30a26 26 0 1 1 0 52 26 26 0 0 1 0-52ZM42 58a21 21 0 1 1 0 42 21 21 0 0 1 0-42ZM158 58a21 21 0 1 1 0 42 21 21 0 0 1 0-42ZM56 178c0-60 14-88 44-88s44 28 44 88ZM6 178c0-50 12-72 36-72 8 0 14 2 19 7-10 16-15 38-15 65ZM194 178c0-50-12-72-36-72-8 0-14 2-19 7 10 16 15 38 15 65Z",
};
const about = {
  follow: ["follow", "heart"], sub: ["sub", "star"], resub: ["sub", "star"], member: ["sub", "star"], gift: ["gift", "gift"], giftsub: ["gift", "gift"], giftbomb: ["gift", "gift"],
  cheer: ["cheer", "gem"], raid: ["raid", "crowd"], donation: ["tip", "coin"], superchat: ["tip", "coin"], supersticker: ["tip", "coin"], reward: ["reward", "star"],
};
// A cut in wood: rays that grow thicker away from the middle, and the thing itself in black.
function cut(parent, shape, className) {
  const rays = [...Array(48)].map((_, i) => `<path d="M100 100L${100 + Math.sin((i - .28) / 48 * 6.2832) * 230} ${100 - Math.cos((i - .28) / 48 * 6.2832) * 230}L${100 + Math.sin((i + .28) / 48 * 6.2832) * 230} ${100 - Math.cos((i + .28) / 48 * 6.2832) * 230}Z"/>`).join("");
  add(parent, "div", "cut " + className).innerHTML = `<svg viewBox="-90 0 380 200" preserveAspectRatio="xMidYMid slice"><g class="rays">${rays}</g><path class="halo" d="${shapes[shape]}"/><path class="thing" fill-rule="evenodd" d="${shapes[shape]}"/></svg>`;
}

function masthead() {
  const head = add(stage, "header", "mast"), price = add(head, "p", "ear"), who = add(head, "strong", "one"), day = add(head, "p", "ear");
  const strip = add(stage, "div", "strip"), edition = add(strip, "span"), social = add(strip, "address"), number = add(strip, "span");
  streamerz.onSettings(() => {
    price.textContent = word("price");
    day.textContent = today().replace(", ", ",\n");
    edition.textContent = word("edition");
    number.textContent = "No. " + (1 + Math.floor((Date.now() / 86400000 - 20000)));
    fit(who, vertical ? 128 : 136, 54);
  });
  return { who, social };
}

// The presses: folded papers go by on a belt. Each is the same small front page.
function belt() {
  const el = add(stage, "div", "belt"), run = add(el, "div", "run");
  for (let i = 0; i < 14; i++) {
    const paper = add(run, "div", "folded");
    add(paper, "b", "", word("extra"));
    for (let k = 0; k < 4; k++) add(paper, "i");
  }
  for (let i = 0; i < 10; i++) add(el, "u").style.left = i * 11 + "%";
}

// Old paper: threads, and a fold across the middle. The chat and the names draw their own piece of the same sheet, which
// can't be told from the background and still leaves them readable over a game.
function paper(under) {
  const canvas = document.createElement("canvas"), ctx = canvas.getContext("2d");
  const [x, y, w, h] = under ? [under.offsetLeft - 20, under.offsetTop - 20, under.offsetWidth + 40, under.offsetHeight + 40] : [0, 0, width, height];
  canvas.width = w;
  canvas.height = h;
  canvas.style.cssText = `position:absolute;left:${x}px;top:${y}px;width:${w}px;height:${h}px`;
  stage.prepend(canvas);
  streamerz.onSettings(() => {
    ctx.setTransform(1, 0, 0, 1, -x, -y);
    ctx.fillStyle = streamerz.settings.main || "#ebe4d3";
    ctx.fillRect(0, 0, width, height);
    for (let i = 0; i < 5200; i++) {
      ctx.fillStyle = i % 3 ? "#5a43200d" : "#ffffff1f";
      ctx.fillRect(i * 7919 % width, i * 104729 % height, 2 + i % 9, 1);
    }
    const fold = ctx.createLinearGradient(0, height * .5 - 60, 0, height * .5 + 60);
    [[0, "#0000"], [.49, "#3b2a1016"], [.51, "#ffffff40"], [1, "#0000"]].forEach(([at, color]) => fold.addColorStop(at, color));
    ctx.fillStyle = fold;
    ctx.fillRect(0, 0, width, height);
    const edge = ctx.createRadialGradient(width / 2, height / 2, height * .45, width / 2, height / 2, Math.hypot(width, height) * .56);
    edge.addColorStop(0, "#0000");
    edge.addColorStop(1, "#6b4a1a3d");
    ctx.fillStyle = edge;
    ctx.fillRect(0, 0, width, height);
  });
}

set({
  background: () => paper(),
  hero(page) {
    const { who, social } = masthead();
    const front = add(stage, "div", "front"), title = add(front, "h1"), line = add(front, "p", "deck");
    const columns = add(front, "div", "columns");
    const story = add(columns, "div", "story"), middle = add(columns, "div", "middle"), other = add(columns, "div", "story");
    const clock = page === "starting" ? (add(middle, "small", "", word("next")), add(middle, "time")) : null;
    cut(middle, { starting: "star", brb: "gem", ending: "heart" }[page], clock ? "low" : "");
    word("news").forEach((text, i) => { const item = add(i % 2 ? other : story, "article"); add(item, "h2", "", text); for (let k = 0; k < 3; k++) add(item, "i"); });
    belt();
    return { title, line, clock, who, social, ready: () => fit(title, vertical ? 210 : 250, 70) };
  },
  frame(box, { corner }) {
    box.classList.toggle("corner", corner);
    add(box, "div", "photo");
    if (!corner) {
      const caption = add(box, "p", "caption");
      streamerz.onSettings(() => { caption.textContent = word("caption"); });
      return masthead();
    }
    const plate = add(box, "div", "plate");
    return { who: add(plate, "strong", "one"), social: add(plate, "address") };
  },
  labels(items) {
    const row = add(stage, "div", "row"), names = {};
    paper(row);
    for (const { kind, title } of items) {
      const cell = add(row, "div");
      add(cell, "small", "one", title);
      names[kind] = add(cell, "b", "one");
    }
    return names;
  },
  sound({ kind }, { tone, noise }) {
    // The page spins in, lands, and the boy who sells it rings his bell.
    for (let i = 0; i < 5; i++) noise({ at: i * .15, long: .16, from: 500 + i * 160, to: 1500 + i * 200, level: .22 + i * .05, attack: .06 });
    noise({ at: .82, long: .12, from: 260, to: 120, level: 1, width: .6 });
    tone({ at: .82, long: .16, from: 130, to: 52, level: .8 });
    for (const at of kind === "raid" ? [1.05, 1.22, 1.39, 1.56, 1.73] : [1.05, 1.24])
      for (const [from, level] of [[2093, .16], [4186, .07], [5588, .05]]) tone({ at, from, long: .7, level });
  },
  alert({ title, user, kind, message, amount }) {
    const [story, shape] = about[kind] || about.reward;
    const paper = add(stage, "div", "extra");
    add(paper, "div", "shout", word("extra"));
    add(paper, "small", "one", title);
    const name = add(paper, "div", "user", user);
    cut(paper, shape, "");
    const text = add(paper, "div", "text");
    add(text, "p", "", word(story).replaceAll("{user}", user).replaceAll("{amount}", kind === "cheer" ? title : amount || "…"));
    if (message) text.parentNode.classList.add("said"), add(text, "p", "quote few", "“" + message + "”");
    fit(name, 150, 44);
    return ended(paper, "gone");
  },
  chat() {
    const page = add(stage, "div", "letters"), head = add(page, "h2");
    paper(page);
    streamerz.onSettings(() => { head.textContent = word("letters"); });
    return add(page, "div", "lines");
  },
});

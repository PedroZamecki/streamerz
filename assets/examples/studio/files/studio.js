// Each page listens only for the feeds it draws. The original index has all three.
const main = document.querySelector("main");
const select = selector => main.querySelector(selector);
const chat = select("aside");
const card = select("section");
const nameplate = select("strong");
const query = new URLSearchParams(location.search);
const styles = new Map([["minecraft", true], ["overworld", true], ["league", false], ["rift", false]]);
const pinned = styles.get(query.get("style")?.toLowerCase());
const plate = query.get("plate")?.toLowerCase();
let world;
streamerz.onSettings(settings => {
  world = pinned ?? styles.get(settings.style?.toLowerCase()) ?? (streamerz.group === "Studio Overworld");
  main.classList.toggle("world", world);
  if (nameplate) {
    const bottom = plate === "bottom" || (plate !== "top" && settings.plate === "Bottom");
    main.classList.toggle("bottom", bottom);
    nameplate.textContent = settings.channel || "Your channel";
  }
});

// Standalone frames fit the camera's own rectangle. The other pages scale uniformly.
if (!main.classList.contains("camera")) {
  function fit() {
    main.style.transform = "scale(" + Math.min(innerWidth / main.offsetWidth, innerHeight / main.offsetHeight) + ")";
  }
  addEventListener("resize", fit);
  fit();
}

function message(line) {
  if (!line.text) return;
  const row = document.createElement("p");
  if (streamerz.testing) {
    row.className = "sample";
    row.addEventListener("animationend", event => {
      if (event.animationName === "dismiss") row.remove();
    });
  }
  const author = document.createElement("em");
  author.textContent = String(line.user || "").slice(0, 24);
  row.append(author, String(line.text).slice(0, 120));
  row.dataset.platform = line.platform || "";
  row.dataset.user = line.userId || "";
  row.dataset.id = line.msgId || "";
  chat.append(row);
  while (chat.childElementCount > 3 || (chat.childElementCount > 1 && chat.offsetHeight > 340)) chat.firstChild.remove();
}

if (chat) {
  streamerz.chat(message, { removed(line) {
    for (const row of [...chat.children]) {
      const data = row.dataset;
      if (data.platform === line.platform && (!line.msgId || data.id === line.msgId) &&
          (!line.userId || data.user === line.userId)) row.remove();
    }
  }});
  streamerz.control("clearChat", () => chat.replaceChildren());
  streamerz.on("studio.sample", () => {
    if (!streamerz.testing) return;
    message({user:"mossy_toad", text:world ? "bring a torch this time" : "THAT FLASH"});
    message({user:"kiwi.exe", text:world ? "what was that noise" : "ok who taught you that"});
    message({user:"soupdragon", text:world ? "diamonds or we riot" : "baron next pls"});
  });
}

if (card) {
  const labels = new Map([
    ["follow", "New follower"], ["sub", "New subscriber"], ["resub", "Resubscribed"],
    ["member", "New member"], ["gift", "New gift"], ["giftsub", "Gift sub"],
    ["giftbomb", "Gift subs"], ["raid", "Incoming raid"], ["cheer", "Cheer"],
    ["superchat", "Super Chat"], ["supersticker", "Super Sticker"],
    ["donation", "Donation"], ["tip", "New tip"]
  ]);
  // What comes with the alert: a pixel item in Minecraft, one of three gold pieces in League.
  const items = { follow: "flower", giftsub: "cake", giftbomb: "cake", gift: "cake", raid: "sword",
    cheer: "coin", donation: "coin", tip: "coin", superchat: "coin", supersticker: "coin" };
  const pending = [];
  function next() {
    if (!pending.length || !card.hidden) return;
    const { kind, title, user } = pending.shift();
    card.dataset.item = items[kind] || "gem";
    select("small").textContent = title;
    select("b").textContent = user;
    card.hidden = false;
  }
  function dismiss() {
    if (card.hidden) return;
    card.hidden = true;
    if (pending.length) requestAnimationFrame(() => requestAnimationFrame(next));
  }
  card.addEventListener("animationend", event => {
    if (event.animationName === "signal" || event.animationName === "drop") dismiss();
  });
  function alertLine({ kind, user, args = {}, cost }) {
    const title = labels.get(kind);
    if (!title || pending.length >= 12 || (Number(args.giftType) === 1 && !args.repeatEnd)) return;
    const detail = kind === "raid" && args.viewers ? args.viewers + " viewers" :
      kind === "cheer" && args.bits ? args.bits + " bits" : cost || args.amount;
    pending.push({ kind, title: detail ? title + ", " + detail : title, user: user || "Anonymous" });
    if (pending.length === 1) next();
  }
  streamerz.alerts(alertLine);
  streamerz.control("skipAlert", dismiss);
  streamerz.on("studio.sample", kind => {
    if (streamerz.testing) alertLine({kind, user:"pixelpaula", args:{viewers:128, bits:500}});
  });
}

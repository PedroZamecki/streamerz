const sz = window.streamerz;
const main = document.querySelector("main");
const world = sz.group === "Studio Overworld";
main.classList.toggle("world", world);
const select = selector => main.querySelector(selector);
select("strong").textContent = sz.settings.channel || "PedroZamecki";
select("span").textContent = world ? "Overworld" : "The Rift";
function fit() {
  main.style.transform = "scale(" + Math.min(innerWidth / main.offsetWidth, innerHeight / main.offsetHeight) + ")";
}
addEventListener("resize", fit);
fit();

const chat = select("aside");
function message(line) {
  if (!line.text) return;
  const row = document.createElement("p");
  if (sz.testing) {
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
  while (chat.firstChild && (chat.childElementCount > 3 || chat.offsetHeight > 340)) chat.firstChild.remove();
}
sz.chat(message, { removed(line) {
  for (const row of [...chat.children]) {
    const data = row.dataset;
    if (data.platform === line.platform && (!line.msgId || data.id === line.msgId) &&
        (!line.userId || data.user === line.userId)) row.remove();
  }
}});

const labels = new Map([
  ["follow", "New follower"], ["sub", "New subscriber"], ["resub", "Resubscribed"],
  ["member", "New member"], ["gift", "New gift"], ["giftsub", "Gift sub"],
  ["giftbomb", "Gift subs"], ["raid", "Incoming raid"], ["cheer", "Cheer"],
  ["superchat", "Super Chat"], ["supersticker", "Super Sticker"],
  ["donation", "Donation"], ["tip", "New tip"]
]);
const card = select("section");
const pending = [];
function next() {
  if (!pending.length) return;
  const { title, user } = pending.shift();
  select("small").textContent = title;
  select("b").textContent = user;
  card.hidden = false;
}
card.addEventListener("animationend", event => {
  if (event.animationName !== "signal") return;
  card.hidden = true;
  if (pending.length) requestAnimationFrame(() => requestAnimationFrame(next));
});
function alertLine({ kind, user, args = {}, cost }) {
  const title = labels.get(kind);
  if (!title || pending.length >= 12 || (Number(args.giftType) === 1 && !args.repeatEnd)) return;
  const detail = kind === "raid" && args.viewers ? args.viewers + " viewers" :
    kind === "cheer" && args.bits ? args.bits + " bits" : cost || args.amount;
  pending.push({ title: detail ? title + " / " + detail : title, user: user || "Anonymous" });
  if (card.hidden && pending.length === 1) next();
}
sz.alerts(alertLine);

// Only an explicit overlay test can request this sample conversation.
sz.on("studio.sample", kind => {
  if (!sz.testing) return;
  message({user:"UmaNanaAi", text:world ? "Check the next cave!" : "That flash!!"});
  message({user:"PedroZamecki", text:world ? "Bring a torch" : "We win this"});
  message({user:"ZameckiCode", text:world ? "Diamond run?" : "Clean combo!"});
  alertLine({kind, user:"UmaNanaAi", args:{viewers:128, bits:500}});
});

// Paint the landscape once. Only the much smaller lights change on each tick.
function sky(ctx, w, h, random) {
  const paper = document.createElement("canvas");
  paper.width = w;
  paper.height = h;
  ctx.canvas.before(paper);
  const pen = paper.getContext("2d");
  const horizon = Math.floor(.69 * h);
  const gradient = (top, bottom, colors) => {
    const g = pen.createLinearGradient(0, top, 0, bottom);
    colors.forEach((c, i) => g.addColorStop(i / (colors.length - 1), c));
    return g;
  };
  pen.fillStyle = gradient(0, horizon, ["#0e092b", "#301458", "#8b277b", "#ff8460"]);
  pen.fillRect(0, 0, w, h);
  const r = Math.min(w * .35, h * .32);
  const x = w / 2, y = horizon - r * 1.06;
  const glow = pen.createRadialGradient(x, y, r * .6, x, y, r * 1.65);
  glow.addColorStop(0, "#ff774cbb");
  glow.addColorStop(1, "#ff378300");
  pen.fillStyle = glow;
  pen.fillRect(0, 0, w, h);
  pen.save();
  pen.beginPath();
  pen.arc(x, y, r, 0, Math.PI * 2);
  pen.clip();
  pen.fillStyle = gradient(y - r, y + r, ["#fff2a7", "#ff9956", "#ff417e", "#bc1c9e"]);
  pen.fillRect(x - r, y - r, r * 2, r * .68);
  for (let i = 0; i < 12; i++) {
    pen.fillRect(x - r, y + r * (-.31 + i * .11), 2 * r, r * (.102 - i * .006));
  }
  pen.restore();

  // Layers of craggy ridges, with the sun lighting the inward faces.
  for (let j = 0; j < 3; j++) {
    const land = ["#8e277d", "#4e196c", "#170d39"][j];
    const light = ["#ff7d97", "#c943a9", "#70269f"][j];
    let a = -8, b = 0;
    while (a < w) {
      const c = a + 8 + random() * 38;
      const slope = Math.abs(c - x) / x;
      const d = horizon - h * (.03 + (.28 - j * .048) * slope + random() * .105 - j * .032);
      if (!b) b = d;
      pen.fillStyle = land;
      pen.beginPath();
      pen.moveTo(a, horizon);
      pen.lineTo(a, b);
      pen.lineTo(c, d);
      pen.lineTo(c, horizon);
      pen.fill();
      pen.fillStyle = light;
      pen.beginPath();
      pen.moveTo(a, b);
      pen.lineTo(c, d);
      pen.lineTo(a + (c - a) * random(), Math.max(b, d) + ((c < x) === (d > b) ? random() * 25 : 1));
      pen.fill();
      a = c;
      b = d;
    }
  }
  pen.fillStyle = gradient(horizon, h, ["#591861", "#210e45", "#090725"]);
  pen.fillRect(0, horizon, w, h - horizon);
  pen.strokeStyle = gradient(horizon, h, ["#ff7fdb", "#b934bb", "#5627ba"]);
  pen.beginPath();
  for (let i = -20; i <= 20; i++) {
    pen.moveTo(x + i * 9, horizon);
    pen.lineTo(x + i * 115, h);
  }
  for (let row = 1; row < h - horizon; row *= 1.37) {
    pen.moveTo(0, horizon + row);
    pen.lineTo(w, horizon + row);
  }
  pen.stroke();

  const stars = Array.from({ length: 115 }, () => ({
    x: random() * w, y: random() * (y - r * .75), size: random() * 1.5, phase: random() * 6
  }));
  let meteor;
  return () => {
    ctx.clearRect(0, 0, w, h);
    ctx.fillStyle = "#fff9fe";
    for (const star of stars) {
      star.phase += .04 + random() * .09;
      ctx.globalAlpha = .55 + Math.sin(star.phase) * .45;
      const s = star.size;
      ctx.fillRect(star.x, star.y, s, s);
      if (s > 1.38) {
        ctx.fillRect(star.x - 3, star.y, 7, .8);
        ctx.fillRect(star.x, star.y - 3, .8, 7);
      }
    }
    if (!meteor && random() < .019) meteor = { x: w * (.4 + random() * .6), y: 0 };
    if (!meteor) return;
    meteor.x -= 9;
    meteor.y += 4;
    const { x: a, y: b } = meteor;
    const trail = ctx.createLinearGradient(a, b, a + 90, b - 40);
    trail.addColorStop(0, "#fff");
    trail.addColorStop(1, "#73edff00");
    ctx.globalAlpha = Math.max(0, 1 - b / (h * .35));
    ctx.strokeStyle = trail;
    ctx.beginPath();
    ctx.moveTo(a, b);
    ctx.lineTo(a + 90, b - 40);
    ctx.stroke();
    if (b > h * .35 || a < -90) meteor = null;
  };
}

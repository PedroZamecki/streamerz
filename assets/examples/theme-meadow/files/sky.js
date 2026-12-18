// The landscape is a still paper cutout. Paint only the petals on the moving layer.
function sky(ctx, w, h, random) {
  const paper = document.createElement("canvas");
  paper.width = w;
  paper.height = h;
  ctx.canvas.before(paper);
  const pen = paper.getContext("2d");
  function oval(x, y, rx, ry, fill, angle = 0) {
    pen.fillStyle = fill;
    pen.beginPath();
    pen.ellipse(x, y, rx, ry, angle, 0, Math.PI * 2);
    pen.fill();
  }
  function shape(fill, path) {
    pen.fillStyle = fill;
    pen.fill(new Path2D(path));
  }
  const wash = pen.createLinearGradient(0, 0, 0, h * .7);
  wash.addColorStop(0, "#ffc997");
  wash.addColorStop(.5, "#ffebc4");
  wash.addColorStop(1, "#fff3d7");
  pen.fillStyle = wash;
  pen.fillRect(0, 0, w, h);
  const sun = Math.min(w * .12, 75);
  oval(w * .81, h * .205, sun, sun, "#fffae1");
  for (const [x, y, s] of [[.11, .19, 1], [.85, .29, .8], [.29, .1, .45], [.02, .42, .6]]) {
    pen.save();
    pen.translate(x * w, y * h);
    pen.scale(s, s);
    shape("#fffae4", "M-119 5Q-110 -6 -61 -5Q-28 -67 10 -29Q41 -36 55 -9Q98 -10 120 5Z");
    oval(70, 14, 36, 2, "#fff8de");
    pen.restore();
  }

  // The hills stretch across either canvas. The cottage and flowers keep their proportions.
  function hill(fill, path) {
    pen.save();
    pen.scale(w / 960, h / 540);
    shape(fill, path);
    pen.restore();
  }
  hill("#d7bf82", "M0 287Q92 268 235 342T590 339Q795 263 960 300V540H0Z");
  hill("#bdb46c", "M0 324Q130 279 360 363T960 311V540H0Z");
  hill("#8d9c61", "M0 342Q277 444 590 360Q858 311 960 330V540H0Z");
  function tree(x, y, size, color) {
    pen.save();
    pen.translate(x, y);
    pen.scale(size, size);
    oval(0, -50, 14, 46, color, .04);
    shape("#494936", "M-2 1L0 -69L2 1Z");
    pen.restore();
  }
  for (let i = 0; i < 15; i++) {
    const x = random() * w * .3;
    tree(x, h * .7 + x * .18, .28 + random() * .63, "#647647");
  }
  hill("#dfad55", "M0 383Q219 315 509 427T960 393V540H0Z");
  hill("#a8a555", "M0 424C420 376 676 428 960 334V540H0Z");
  const x = .77 * w, y = .718 * h;
  tree(x + 77, y - 6, 1.07, "#556739");
  tree(x + 98, y - 10, .78, "#697741");
  tree(x - 81, y + 7, .64, "#607844");
  pen.save();
  pen.translate(x, y);
  shape("#96422b", "M17 -42V-72H29V-42Z");
  shape("#fff1c9", "M-56 5V-33L-31 -59L-4 -33V5Z");
  shape("#efc58d", "M-5 -33H55V5H-5Z");
  shape("#b24d2d", "M-64 -31L-31 -65H32L65 -31H-4L-31 -58L-56 -31Z");
  shape("#5b3f2c", "M-40 5V-14Q-32 -27 -24 -14V5ZM7 -22H18V-9H7ZM31 -22H42V-9H31Z");
  oval(-31, -36, 5, 5, "#814429");
  pen.restore();
  hill("#778843", "M0 420C444 464 807 383 960 365V540H0Z");
  hill("#efcc8a", "M736 389Q516 440 630 455T830 540H940Q907 454 658 446Q590 430 750 388Z");
  hill("#405e41", "M0 399Q328 401 660 540H0Z");
  hill("#2e503e", "M960 397Q763 440 620 540H960Z");

  for (let i = 0; i < 130; i++) {
    const side = random() < .5;
    const inset = random() * w * (side ? .38 : .21);
    const x = side ? inset : w - inset;
    const y = h * (.8 + .25 * random() + .38 * inset / w);
    const size = 2 + random() * 7;
    pen.save();
    pen.translate(x, y);
    pen.rotate(random() * .8 - .4);
    pen.fillStyle = "#a8ac5b";
    pen.fillRect(-.7, 0, 1.4, 54);
    oval(-6, 18, 9, 3, "#84914d", .65);
    oval(6, 27, 9, 3, "#a8ac5b", -.65);
    const color = ["#fff0cc", "#ed8146", "#edb03c", "#ffbaa0"][i % 4];
    for (let j = 0; j < 6; j++) {
      pen.rotate(Math.PI / 3);
      oval(0, size, size * .58, size, color);
    }
    oval(0, 0, size * .7, size * .7, "#a34c2e");
    pen.restore();
  }
  // Small flecks in the paper, applied just once.
  for (let i = 0; i < 30000; i++) {
    pen.fillStyle = i % 2 ? "#65330c11" : "#fff6cc22";
    pen.fillRect(random() * w, random() * h, 1, 1);
  }
  const petals = Array.from({ length: 26 }, () => ({
    x: random() * w, y: random() * h, phase: random() * 6, speed: .4 + random(), size: 2 + random() * 4
  }));
  return () => {
    ctx.clearRect(0, 0, w, h);
    for (const p of petals) {
      p.phase += .04;
      p.y += p.speed;
      p.x += .5 + Math.sin(p.phase) * .95;
      if (p.x > w + 10 || p.y > h + 10) {
        p.x = random() * w - 20;
        p.y = -10;
        p.speed = .4 + random();
      }
      ctx.fillStyle = p.size > 4 ? "#e87c4999" : "#fffaf0d9";
      ctx.beginPath();
      ctx.ellipse(p.x, p.y, p.size, 1.8 + Math.sin(p.phase), p.phase, 0, Math.PI * 2);
      ctx.fill();
    }
  };
}

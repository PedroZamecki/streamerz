// A phosphor plotting tube and an orbit drawn on a paper pad.
function toggles(parent, count) {
  const bank = add(parent, "div", "bank");
  for (let i = 0; i < count; i++) add(bank, "i");
}

function plot(panel) {
  const glass = add(panel, "div", "glass");
  const map = add(glass, "div", "map");
  // The longitudes converge at the poles. The craft travels along a tilted ellipse.
  for (let i = 1; i <= 5; i++) {
    const meridian = add(map, "i");
    meridian.style.width = Math.sin(i * Math.PI / 10) * 100 + "%";
    const latitude = add(map, "i");
    latitude.style.height = i * 16 + "%";
  }
  const route = add(glass, "div", "route");
  add(route, "i");
  const scale = add(glass, "div", "scale");
  for (const n of ["0", "30", "60", "90", "120", "150", "180"]) add(scale, "small", "", n);
  return add(glass, "time");
}

set({
  background() {
    add(stage, "div", "metal cover");
    for (const side of ["left", "right"]) {
      const edge = add(stage, "div", "edge " + side);
      for (let i = 0; i < 4; i++) add(edge, "i");
    }
    add(stage, "div", "vents");
  },
  hero(page) {
    const machine = add(stage, "div", "machine");
    const clock = plot(machine);
    toggles(machine, 6);
    const pad = add(stage, "article", "pad");
    const id = add(pad, "header");
    add(id, "span", "", "MC / 01");
    add(id, "b", "", ({ starting: "T-01", brb: "T-02", ending: "T-03" })[page]);
    const title = add(pad, "h1", "display"), line = add(pad, "p", "few");
    const chart = add(pad, "div", "chart");
    add(chart, "i");
    add(chart, "i");
    return { title, line, clock, ...byline(pad), ready: () => fit(title, 175, 50) };
  },
  frame(box, { corner }) {
    box.classList.toggle("corner", corner);
    toggles(box, corner ? 2 : 4);
    return byline(box);
  },
  labels: creditsRow,
  chat: messages,
  alert: announcement,
  sound({ kind }, { noise, tone }) {
    // The transmitter opens, plays the two call tones and closes.
    noise({ from: 2100, to: 1300, long: .18, level: .35 });
    [890, 1190, ...(kind === "raid" ? [1590] : [])].forEach((from, i) =>
      tone({ at: .09 + i * .14, from, long: .24, level: .35 }));
    noise({ at: .52, from: 2400, to: 500, long: .14, level: .3 });
  },
});

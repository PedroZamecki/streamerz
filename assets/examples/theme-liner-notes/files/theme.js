// The lacquer stays still under the light. Only its printed centre turns.
function vinyl(parent) {
  const record = add(parent, "div", "vinyl");
  add(record, "i");
}

function tape(parent) {
  const cassette = add(parent, "div", "tape");
  const window = add(cassette, "div");
  add(window, "i");
  add(window, "i");
  return add(cassette, "time");
}

set({
  background() {
    add(stage, "div", "desk cover");
    add(stage, "div", "jacket");
    add(stage, "div", "cable");
  },
  hero(page) {
    const album = add(stage, "div", "album");
    vinyl(album);
    const sleeve = add(album, "article", "sleeve");
    const catalogue = add(sleeve, "header");
    add(catalogue, "b", "", "LP / 0" + ({ starting: 1, brb: 2, ending: 3 })[page]);
    add(catalogue, "i");
    add(catalogue, "b", "", "33 RPM");
    const title = add(sleeve, "h1", "display"), line = add(sleeve, "p", "few");
    add(sleeve, "div", "swing");
    const clock = tape(album);
    if (page !== "starting") add(clock.parentElement, "time", "", page === "brb" ? "B-01" : "B-02");
    return { title, line, clock, ...byline(sleeve), ready: () => fit(title, 160, 46) };
  },
  frame(box, { corner }) {
    box.classList.toggle("corner", corner);
    vinyl(box);
    return byline(box);
  },
  chat: messages,
  labels: creditsRow,
  alert(info) {
    vinyl(stage);
    return announcement(info);
  },
  sound({ kind }, { noise, tone }) {
    // Needle drop, a little surface noise and a plucked minor seventh.
    noise({ from: 680, to: 180, long: .09, level: .6 });
    noise({ from: 3900, to: 2000, long: .72, level: .08 });
    const key = kind === "raid" ? 196 : 147;
    for (const [i, ratio] of [1, 1.5, 1.78, 2.38].entries())
      tone({ at: .13 + i * .085, from: key * ratio, type: "triangle", long: 1.1, level: .32 });
  },
});

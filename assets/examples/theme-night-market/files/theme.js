// Each paper lantern is stretched around a wire spiral and suspended by its own hook.
function lantern(parent) {
  const lamp = add(parent, "div", "lantern");
  add(lamp, "i");
}
function noodles(parent) {
  const bowl = add(parent, "div", "bowl");
  // The sheen on the glaze, the egg and the slices of spring onion are paths, drawn once.
  bowl.innerHTML = `<svg viewBox="0 0 600 410" xmlns="http://www.w3.org/2000/svg">
    <defs>
      <linearGradient id="glaze"><stop stop-color="#aa3927"/><stop offset=".32" stop-color="#ff743f"/><stop offset=".78" stop-color="#d7432f"/><stop offset="1" stop-color="#732235"/></linearGradient>
      <pattern id="waves" width="64" height="30" patternUnits="userSpaceOnUse"><path d="M0 24Q32 -12 64 24M0 33Q32 -3 64 33" stroke="#ffd89e" fill="none" stroke-width="5"/></pattern>
    </defs>
    <g stroke="#35202a" stroke-width="8" stroke-linejoin="round">
      <path fill="#6d2a34" d="M189 330h222l-14 49q-97 28-194 0Z"/>
      <path fill="url(#glaze)" d="M26 170Q65 366 300 366T574 170Z"/>
      <path fill="url(#waves)" stroke="none" d="M74 268Q310 335 526 268L472 314Q297 354 128 314Z"/>
      <ellipse cx="300" cy="169" rx="276" ry="102" fill="#fff0c5"/>
      <ellipse cx="300" cy="178" rx="247" ry="74" fill="#c65b23" stroke="#e39b43"/>
      <path d="M103 151L67 49L178 9L215 131ZM188 138L196 22L304 38L277 161" fill="#264640"/>
      <path d="M149 171q44-64 94-10t108-16t93 16m-323 24q47-56 107-5t102-4t121-2m-266 34q31-16 63 8t103-7t112-17" fill="none" stroke="#ffcf64" stroke-width="14"/>
      <ellipse cx="165" cy="166" rx="72" ry="53" fill="#fff3cd" transform="rotate(-19 165 166)"/>
      <circle cx="163" cy="168" r="32" fill="#ff9b2e" stroke="#ffb342"/>
      <path d="M301 162L536 7L547 23L310 173ZM338 173L579 62L586 82L345 183Z" fill="#f5ae59"/>
      <g fill="none" stroke="#86af55" stroke-width="12">
        <ellipse cx="438" cy="188" rx="18" ry="12"/><ellipse cx="394" cy="198" rx="17" ry="10"/>
        <ellipse cx="337" cy="213" rx="16" ry="9"/><ellipse cx="460" cy="153" rx="18" ry="9"/>
      </g>
    </g>
  </svg>`;
  for (let i = 0; i < 3; i++) add(bowl, "i");
}
set({
  background() {
    add(stage, "div", "street cover");
    const shops = add(stage, "div", "shops");
    for (let i = 0; i < (vertical ? 6 : 10); i++) {
      const shop = add(shops, "div");
      add(shop, "b");
      add(shop, "i");
    }
    add(stage, "div", "counter");
    const beam = add(stage, "div", "beam");
    for (let i = 0; i < (vertical ? 5 : 9); i++) lantern(beam);
  },
  hero() {
    const sign = add(stage, "article", "sign");
    const title = add(sign, "h1", "display"), line = add(sign, "p", "few");
    noodles(stage);
    const clock = add(stage, "time");
    return { title, line, clock, ...byline(sign), ready: () => fit(title, 150, 48) };
  },
  frame(box, { corner }) {
    box.classList.toggle("corner", corner);
    lantern(box);
    return byline(box);
  },
  labels: creditsRow,
  chat: messages,
  alert(info) {
    const done = announcement(info);
    lantern(stage.lastElementChild);
    return done;
  },
  sound({ kind }, { tone, noise }) {
    // Porcelain struck twice by a pair of bamboo chopsticks.
    for (const at of kind === "raid" ? [0, .11, .22, .33] : [0, .18]) {
      noise({ at, from: 1800, to: 800, long: .06, level: .22 });
      for (const [from, level] of [[1320, .26], [2780, .12], [4290, .05]])
        tone({ at, from: from * (at ? 1.18 : 1), long: .46, level });
    }
  },
});

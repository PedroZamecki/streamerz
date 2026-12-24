// A column changes only when the head reaches a new cell. Paint the fading
// tail from a strip of cached glyphs instead of shaping text every frame.
function sky(ctx, w, h, random) {
  const glyphs = "0101010ABCDEF0123456789{}[]:<>/=";
  const tile = 13;
  const strip = document.createElement("canvas");
  strip.width = glyphs.length * tile;
  strip.height = tile * 2;
  const ink = strip.getContext("2d");
  ink.font = "bold 12px monospace";
  let accent;
  const pick = () => Math.floor(random() * glyphs.length);
  const columns = Array.from({ length: Math.ceil(w / tile) }, (_, i) => ({
    x: i * tile, y: Math.floor(random() * h / tile), speed: 1 + Math.floor(random() * 4),
    phase: Math.floor(random() * 4), tail: Array.from({ length: 9 + Math.floor(random() * 22) }, pick)
  }));
  let frame = 0;
  return () => {
    const refresh = accent !== streamerz.settings.accent;
    if (refresh) {
      accent = streamerz.settings.accent;
      ink.clearRect(0, 0, strip.width, strip.height);
      for (const row of [0, 1]) {
        ink.fillStyle = row ? "#edfff3" : accent;
        for (let i = 0; i < glyphs.length; i++) ink.fillText(glyphs[i], i * tile + 3, row * tile + 11);
      }
    }
    for (const col of columns) {
      if (!refresh && (frame + col.phase) % col.speed) continue;
      const { x, tail } = col;
      ctx.clearRect(x, (col.y - tail.length + 1) * tile, tile, tail.length * tile);
      if (++col.y - tail.length > h / tile) col.y = -Math.floor(random() * 22);
      tail.pop();
      tail.unshift(pick());
      if (random() < .4) tail[Math.floor(random() * tail.length)] = pick();
      for (let i = 0; i < tail.length; i++) {
        const y = (col.y - i) * tile;
        if (y < 0 || y >= h) continue;
        ctx.globalAlpha = i ? .83 * (1 - i / tail.length) ** 1.6 : .95;
        ctx.drawImage(strip, tail[i] * tile, i ? 0 : tile, tile, tile, x, y, tile, tile);
      }
    }
    frame++;
  };
}

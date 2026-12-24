Put the chat of every platform on screen.

1. `overlays`: use the look already there if it has a `chat` page. Otherwise add `chat` from `overlay_examples` and duplicate it.
2. Set with `overlay_save`: which platforms show, text size (at least 22 px on 1920x1080), how many lines, how long they stay, whether commands and bots are hidden. A see-through page, with an outline or a soft plate behind the text so it reads over any game.
3. Long names, long words and emotes must wrap inside the box.
4. `overlay_shot` with `test` twice: once with short lines, once with many. Fix what overflows.
5. `obs_layout` for free room beside the camera; then `overlay_add_to_obs`. Make a narrower one for the vertical canvas when there is one.
6. `overlay_test`, then `doctor`.

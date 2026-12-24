Make the Starting soon, Be right back and Ending screens.

1. `stream_studio` with `refresh: true` for the canvases and scenes that exist; `overlays` for a look to match.
2. Start from a `theme-` example (it has `starting`, `brb` and `ending`, both sizes) or `starting-soon` for one screen alone. Duplicate it before changing it.
3. With `overlay_save`, set the name, socials, the countdown minutes and the texts in the streamer's language. Name, socials, colours and fonts come from My look (`overlay_look`) when it is set. The countdown ends on a friendly line, never on 00:00 forever.
4. Movement that never repeats: draw on a canvas at about 20 frames a second from `crypto.getRandomValues`. No recorded loop.
5. `overlay_shot` each page in both sizes. Fix what is cut or hard to read.
6. `stream_action` `studio.build` with only these scenes in `scenes`, linked main to vertical. Keep scenes that exist.
7. `doctor`, and say which scene to press before going live.

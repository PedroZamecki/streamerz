Build a whole stream look: one theme, every scene, both canvases.

1. `stream_studio` with `refresh: true`: note the scenes that exist, whether there is a vertical canvas and the camera input's name. `setup_overview`: is OBS connected, is the HTTP server on? If it is off, turn it on (`core_action`, domain `integrations`, action `http.enable`).
2. `overlay_examples` lists the `theme-` looks. Add the closest one with `add`, then `overlay_duplicate` it under a name that fits the look asked for, so the original stays clean.
3. `overlay_read` its settings and files. With `overlay_save`, set the streamer's name, socials, colours, countdown and language, then change the drawing itself to match the look asked. Keep the page names and `scenes.json`. Animate on a canvas at about 20 frames a second, with random values from `crypto.getRandomValues`, so nothing repeats and OBS stays light.
4. Give each alert a sound: `sounds/follow.wav`, `sounds/subscription.wav`, `sounds/gifted.wav`, `sounds/tip.wav`, `sounds/cheer.wav` and `sounds/raid.wav` work in every overlay.
5. `overlay_shot` every page, vertical ones too, with `test` data. Fix cut text, low contrast and anything over the face camera, and look again.
6. `stream_action` `studio.build` with `value: {overlay, camera}` makes and links every scene. If scenes with the same names exist, keep them and say so; remove one only when the streamer asked for that (`scene.remove` with `confirm: true`).
7. `obs_stage_shot` one scene of each canvas, `overlay_test` the alerts, then `doctor`.

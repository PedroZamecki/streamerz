Make an animated transition (a stinger) and put it in OBS.

1. `obs_transitions` with op `list`: what is there, the one in use, and `canAdd`. When `canAdd` is false, stop and say that OBS needs the newest Streamerz module. Offer it with `stream_action` `doctor.install` (or the notice on the Stream page), and go on without it only if the streamer wants the file alone.
   - A transition is always OBS's own, in OBS's list. Never imitate one with an overlay or a browser source over the scenes: it doesn't show among OBS's transitions, runs all the time and can't cover the change.
   - If the scenes already have such an overlay, say so and offer to make a real one from its page (`html`), then to take the overlay out of the scenes.
2. Take the colours, the words and the picture from what the streamer already has: `overlays`, then `overlay_palette` on their main one. A picture is named `overlay/file`.
3. Choose. A plain request fits one of the styles (slats, circles, blocks, waves) with three colours. For a style of its own, write `html`:
   - one page with everything inside it, the size of the canvas (use `vw`, `vh` and `vmin`, never fixed pixels), no libraries, no network;
   - see-through at the first and the last frame, and the whole screen covered for at least 100 ms near the middle, because the scene changes there;
   - moved by CSS animations, the Web Animations API or `requestAnimationFrame`. 0.8 to 1.6 seconds is right for most; a logo needs about 1.5;
   - `{{logo}}` where the picture's address goes.
4. op `preview` with the same values. Look at the frames: the words are readable, nothing is cut off, no gap at the cut (`coveredAtCut` at least 0.99) and no errors. Fix and preview again until it is right.
   - When `list` gave a `vertical` part, preview it again with `canvas` `vertical`: the same page has to look right and cover the screen when it is taller than wide.
5. op `stinger` with a short name, a `sound` (`sounds/whoosh.wav` fits most, or none) and `use` true. To change it later, send the same name with only what changes.
   - With `vertical.follows` true the vertical canvas gets it by itself, drawn as tall as it. Look at `vertical` in the answer: when `added` is false, say why.
   - One made before the vertical canvas was there: op `use` with its name and `canvas` `vertical` draws it tall and picks it there.
6. If only some scenes should have it, use op `scene` for each instead of `use`. The vertical scene linked to each one gets it too.
7. Say its name, how long it takes, which scenes use it, on the vertical canvas too, and that changing scene in OBS shows it.
8. Finish with `doctor`.

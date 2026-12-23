Make an animated transition (a stinger) and put it in OBS.

1. `obs_transitions` with op `list`: what is there, the one in use, and `canAdd`. When `canAdd` is false, say that the Streamerz module in OBS is needed (Stream > OBS Plugin Doctor) and go on only if the streamer wants the file alone.
2. Take the colours, the words and the picture from what the streamer already has: `overlays`, then `overlay_palette` on their main one. A picture is named `overlay/file`.
3. Choose. A plain request fits one of the styles (slats, circles, blocks, waves) with three colours. For a style of its own, write `html`:
   - one page with everything inside it, the size of the canvas (use `vw`, `vh` and `vmin`, never fixed pixels), no libraries, no network;
   - see-through at the first and the last frame, and the whole screen covered for at least 100 ms near the middle, because the scene changes there;
   - moved by CSS animations, the Web Animations API or `requestAnimationFrame`. 0.8 to 1.6 seconds is right for most; a logo needs about 1.5;
   - `{{logo}}` where the picture's address goes.
4. op `preview` with the same values. Look at the frames: the words are readable, nothing is cut off, no gap at the cut (`coveredAtCut` at least 0.99) and no errors. Fix and preview again until it is right.
5. op `stinger` with a short name, a `sound` (`sounds/whoosh.wav` fits most, or none) and `use` true. To change it later, send the same name with only what changes.
6. If only some scenes should have it, use op `scene` for each instead of `use`.
7. Say its name, how long it takes, which scenes use it, and that changing scene in OBS shows it.
8. Finish with `doctor`.

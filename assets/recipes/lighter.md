Make OBS lighter: overlays that never change become films or pictures.

1. `obs_lighter` with op `check`. While `state` is `looking`, ask `list` again. When it is refused because OBS is live or recording, say so and stop: it waits until the stream ends. When there is a `hint`, films would cost less with the newest Streamerz module in OBS: offer that first (`stream_action` `doctor.install`; OBS has to start again after it), then check again.
2. Tell the streamer what was found, in plain words: the rows with `ticked` true are worth it (say what each takes now and after, as the row says), the others bring little. Name what stays a page only when they ask, or when the reason can be fixed in step 5.
3. Ask which to do, then op `apply` with those `ids`. Each film takes about 25 seconds; while `state` is `making`, ask `list` again. Look at the frames in the answer, and say what is in `failed`.
   - A sound that plays with the film is rare: only when they ask, with a sound of the overlay.
4. `obs_stage_shot` or `overlay_shot` isn't needed: the film has the page's place, size, filters and name. Say that `undo` puts the page back at any time.
5. Pages that can become lighter with a change to the overlay, when the streamer wants it:
   - one that mixes something live (chat, an alert, the clock, a name from the settings that an action changes) with a moving background: move the background to a page of its own;
   - one with a `costNow` over 10 draws all the time: make it draw only when something happens. Nothing may move for ever in a page that waits (a blinking dot, a glow, a scan line, a `requestAnimationFrame` that never stops): animate what arrives, then stop;
   - one that plays a video or a GIF of its own: use that file as a media source in OBS.
6. When an overlay's files or settings change later, its film shows the older look: `made` says `changed`, and op `again` draws it anew.

Show the streamer's name and socials on screen.

1. Find the names: `setup_overview` has the channels that are signed in. Ask for the others in one question.
2. If there is a look with a `labels` page, set it there. Otherwise write a small page with `overlay_save`: one line that changes every 8 to 12 seconds, each with the platform's logo (pages can use `/overlays/-/icons/`) and handle.
3. Same font and colours as the other overlays; at least 24 px on 1920x1080, and away from the corners a phone cuts off on the vertical canvas.
4. `overlay_shot`, fix, then `overlay_add_to_obs`. Check with `doctor`.

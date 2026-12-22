Set up song requests.

1. `setup_overview`: is Spotify or Pear Desktop connected? Prefer the one that is. With neither, open its setup in Integrations and stop there: the login is the streamer's.
2. `list_templates`: "Song requests (Spotify)" or the Pear Desktop one. `add_template` brings the commands (request, current song, skip, queue).
3. Set limits that keep it friendly: songs up to 6 minutes, 2 waiting per person, no repeats of what is queued.
4. For the screen, add `now-playing` and, if wanted, `song-queue` from `overlay_examples`, in the look of the other overlays. `overlay_shot`, then `overlay_add_to_obs`.
5. `run_scenario` a request, then `doctor`.

Make alerts for follows, subscriptions, gifts, tips and raids.

1. `setup_overview`: which platforms are signed in. Leave out what none of them has.
2. If the streamer already has a look (`overlays`), read its `alerts` page and work there. Otherwise add `alert-box` from `overlay_examples` and duplicate it under a clear name.
3. With `overlay_save`, set one rule for each event: its text in the streamer's language (`%user%`, `%amount%`), how long it stays, its volume and its sound. Ready sounds in every overlay: `sounds/follow.wav`, `subscription.wav`, `gifted.wav`, `tip.wav`, `cheer.wav`, `raid.wav`, `gift.wav`, `goal.wav`, `win.wav`. Use a different one for each kind, louder for rarer events.
4. Match the other overlays: `overlay_look` has the streamer's colours and fonts, `overlay_palette` reads an overlay's. Use a font with character for the name, and a real picture for each kind (`overlay_art`), not a rounded box with an icon.
5. `overlay_shot` with `test`, look at it, fix, and look again. Then `overlay_test`.
6. Offer it to OBS with `overlay_add_to_obs` in the scenes that are live (not Starting soon or Ending). It goes above everything else.
7. `doctor`, and say how to test it: the Test tab of the overlay.

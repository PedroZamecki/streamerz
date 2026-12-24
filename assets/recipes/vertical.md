Make a vertical version of the scenes.

1. `stream_studio` with `refresh: true`. Without a vertical canvas, say that OBS needs Aitum Vertical and open its page (`stream_action` `doctor.open`); stop there.
2. For each main scene that has no vertical twin: `scene.create` on the vertical canvas, then `scene.link`.
3. Put the same sources in with `layer.create` kind `existing`: the game cropped to its middle in the upper part, the camera full width below it or the other way round, never stretched. Overlays use their `-vertical` page.
4. Keep names, chat and alerts out of the bottom 20 percent and the right 15 percent, where TikTok draws its own buttons.
5. A game with its HUD in the corners: offer cutouts (`cutout.begin`, `cutout.update`, `cutout.plan`, `cutout.apply`) for the parts that matter.
6. `obs_stage_shot` each vertical scene and fix what overlaps. Then `doctor`.

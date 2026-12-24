React to TikTok gifts.

1. `setup_overview`: TikTok must have a channel set. `tiktok_gifts` lists the gifts with their price in diamonds.
2. Add `tiktok-gifts` from `overlay_examples` (or `top-gifters` for a ranking) and duplicate it.
3. Make levels by price rather than one rule per gift: small (a quick line, `sounds/gift.wav`), medium (a card, `sounds/cheer.wav`), large (full celebration, `sounds/win.wav`). Combos count up on one card, never one card each.
4. For an answer in chat or in OBS, use `create_simple_automation` with the gift trigger; `preview_gift_trigger` shows what it would match before it is saved.
5. `overlay_shot` with `test`, `overlay_add_to_obs` on the vertical canvas first, `overlay_test`, then `doctor`.

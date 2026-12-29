# OBS Studio / Face Filters (sub-actions)

Looks that follow a face on a camera in OBS: hats, glasses, make-up, effects and your own pictures. They need the
face filters add-on. The page **Face filters** shows them all and puts the add-on in place.

## Set Face Filter

- Kind: sub-action
- Code: 99770
- Type: ObsSetFaceFilter
- Category: OBS Studio/Face Filters
- Needs: an OBS connection on this computer (Stream Apps) and the face filters add-on in it (Face filters page)

Puts a look or a picture on the face, until it is taken off. This sub-action is Streamerz only: Streamer.bot does not have it, and skips it in an export.

### Fields

| Field | Key | What it holds |
| --- | --- | --- |
| Connection (empty: any) | `connectionId` | The OBS connection to use, on this computer. Empty: the one that is connected. |
| Camera (empty: the one in use) | `sourceName` | The camera's name in OBS. Empty: the one with a look on, else the one chosen on the Face filters page. |
| Look | `look` | A look of the gallery (`cat`, `top_hat`), by its id or its name on screen, one imported in OBS, one of your own, or several with commas between them. An expression works too, so a viewer can choose: `%rawInput%`. |
| Take the others off | `alone` | Takes everything else off. Without it, a look takes the place of another of its group (a hat for a hat), and all else stays. |
| Or a picture file | `file` | The full path of a picture on this computer, instead of a look. |
| Place | `place` | Where the picture goes: forehead, brows, eyes, eye, nose, lip, mouth, chin, cheek, ear, temple, brow, corner or jaw. Empty: the nose. |
| Size | `size` | Percent, 10 to 300. Empty: 100. |
| To the right | `x` | In hundredths of the width between the eyes, -200 to 200. Empty: 0. |
| Up | `y` | The same, up. Empty: 0. |
| Turn | `angle` | Degrees clockwise, -180 to 180. Empty: 0. |
| Opacity | `opacity` | Percent, 0 to 100. Empty: 100. |
| Colour | `color` | As #rrggbb, for the looks with a part that takes one. Empty: as drawn. |

### Arguments

- `faceFilters`: the names of what is on after the step, with commas between them.

## Remove Face Filter

- Kind: sub-action
- Code: 99771
- Type: ObsRemoveFaceFilter
- Category: OBS Studio/Face Filters
- Needs: an OBS connection on this computer (Stream Apps) and the face filters add-on in it (Face filters page)

Takes a look off, or all of them. This sub-action is Streamerz only: Streamer.bot does not have it, and skips it in an export.

### Fields

| Field | Key | What it holds |
| --- | --- | --- |
| Connection (empty: any) | `connectionId` | The OBS connection to use, on this computer. Empty: the one that is connected. |
| Camera (empty: the one in use) | `sourceName` | The camera's name in OBS. Empty: the one with a look on, else the one chosen on the Face filters page. |
| Look (empty: all) | `look` | The look to take off. Empty: everything. |

### Arguments

- `faceFilters`: the names of what is on after the step, with commas between them.

## Next Face Filter

- Kind: sub-action
- Code: 99772
- Type: ObsNextFaceFilter
- Category: OBS Studio/Face Filters
- Needs: an OBS connection on this computer (Stream Apps) and the face filters add-on in it (Face filters page)

Goes on to the next look of the gallery, and back to the first after the last one. It takes the others off. This sub-action is Streamerz only: Streamer.bot does not have it, and skips it in an export.

### Fields

| Field | Key | What it holds |
| --- | --- | --- |
| Connection (empty: any) | `connectionId` | The OBS connection to use, on this computer. Empty: the one that is connected. |
| Camera (empty: the one in use) | `sourceName` | The camera's name in OBS. Empty: the one with a look on, else the one chosen on the Face filters page. |
| Group (empty: all looks) | `group` | Only goes through one group: animals, hats, glasses, makeup, paint, magic, shape, season or colour. |

### Arguments

- `faceFilters`: the names of what is on after the step, with commas between them.

## Show Face Filter For

- Kind: sub-action
- Code: 99773
- Type: ObsShowFaceFilterFor
- Category: OBS Studio/Face Filters
- Needs: an OBS connection on this computer (Stream Apps) and the face filters add-on in it (Face filters page)

Puts a look or a picture on for some seconds, over what is on already. OBS takes it off, also with Streamerz closed. The action goes on at once. This sub-action is Streamerz only: Streamer.bot does not have it, and skips it in an export.

### Fields

| Field | Key | What it holds |
| --- | --- | --- |
| Connection (empty: any) | `connectionId` | The OBS connection to use, on this computer. Empty: the one that is connected. |
| Camera (empty: the one in use) | `sourceName` | The camera's name in OBS. Empty: the one with a look on, else the one chosen on the Face filters page. |
| Look | `look` | A look of the gallery (`cat`, `top_hat`), by its id or its name on screen, one imported in OBS, one of your own, or several with commas between them. An expression works too, so a viewer can choose: `%rawInput%`. |
| Seconds (1 to 3600) | `seconds` | How long. Without a good number nothing is put on. |
| Or a picture file | `file` | The full path of a picture on this computer, instead of a look. |
| Place | `place` | Where the picture goes: forehead, brows, eyes, eye, nose, lip, mouth, chin, cheek, ear, temple, brow, corner or jaw. Empty: the nose. |
| Size | `size` | Percent, 10 to 300. Empty: 100. |
| To the right | `x` | In hundredths of the width between the eyes, -200 to 200. Empty: 0. |
| Up | `y` | The same, up. Empty: 0. |
| Turn | `angle` | Degrees clockwise, -180 to 180. Empty: 0. |
| Opacity | `opacity` | Percent, 0 to 100. Empty: 100. |
| Colour | `color` | As #rrggbb, for the looks with a part that takes one. Empty: as drawn. |

### Arguments

- `faceFilters`: the names of what is on after the step, with commas between them.

## Play Face Effect

- Kind: sub-action
- Code: 99794
- Type: ObsPlayFaceEffect
- Category: OBS Studio/Face Filters
- Needs: an OBS connection on this computer (Stream Apps) and the face filters add-on in it (Face filters page)

Plays a timed effect on the face once (a hammer that goes BONK, a pie), and it leaves by itself. The action goes on at once. This sub-action is Streamerz only: Streamer.bot does not have it, and skips it in an export.

### Fields

| Field | Key | What it holds |
| --- | --- | --- |
| Connection (empty: any) | `connectionId` | The OBS connection to use, on this computer. Empty: the one that is connected. |
| Camera (empty: the one in use) | `sourceName` | The camera's name in OBS. Empty: the one with a look on, else the one chosen on the Face filters page. |
| Effect | `effect` | An effect of the add-on (`bonk`, `duck`, `pie`, `abduct`, `tomato`), one imported in OBS (`obs_NAME`) or one of your own (`own:NAME`). An expression works too, so a viewer can choose: `%rawInput%`. |
| Size | `size` | Percent, 10 to 300. Empty: 100. |
| Speed | `speed` | Percent, 25 to 400. Empty: 100. |

### Arguments

None set.

## Stop Face Effect

- Kind: sub-action
- Code: 99795
- Type: ObsStopFaceEffect
- Category: OBS Studio/Face Filters
- Needs: an OBS connection on this computer (Stream Apps) and the face filters add-on in it (Face filters page)

Ends the effect playing on a camera. The looks stay on. This sub-action is Streamerz only: Streamer.bot does not have it, and skips it in an export.

### Fields

| Field | Key | What it holds |
| --- | --- | --- |
| Connection (empty: any) | `connectionId` | The OBS connection to use, on this computer. Empty: the one that is connected. |
| Camera (empty: the one in use) | `sourceName` | The camera's name in OBS. Empty: the one with a look on, else the one chosen on the Face filters page. |

### Arguments

None set.

# Looks of your own

A look is a small JSON text: what a face wears. It is only numbers and names: it can't run anything, and
opens only the pictures and models beside it. One that isn't right is refused with the
reason, and what was on stays on.

There are three ways to make one:

- **On the page.** Open **Face filters** and press **Make your own**. Open a 3D model or a picture, start with a shape, or
  start from any look. Everything below has a control there, and **Edit JSON** shows the text itself.
- **With an assistant.** **Ask an assistant**, in the same place, opens the chat with the task ready. It writes the look,
  looks at it on a mannequin, and it shows up in the gallery.
- **By hand or with any MCP client.** `obs_face` has it all: `guide` (this page and the schema), `read`, `write`, `check`,
  `render` and `use`. See [MCP](MCP.md).

## Where it is kept

A look is a folder in `faces`, beside `streamerz.json`, with the look's name:

| file | |
| --- | --- |
| `look.json` | the look, as described here |
| `shades.glb`, `ears.png` | the one model or picture it names, if any |
| `preview.png` | its picture in the gallery, drawn when it is saved |

**Open folder** in the look's right-click menu goes there. A saved look is only replaced once OBS drew the new one, so a
mistake never costs what worked. A folder that starts with `.draft-` is a look somebody is making right now.

`save_look` keeps the text alone, as `faces/NAME.json`. Those from before go on working, and become a folder when they
are changed on the page.

## Share one

**Share as a file** writes one `.streamerz` file: a zip with `about.json` (`{"format": 1, "kind": "look", "name": ...}`),
`look.json` and the model or picture. Whoever gets it opens it with **Make your own**, or drops it on the page. It says
what it holds, shows the look on a mannequin, and keeps it only when they press Save.

## The format

```json
{
  "id": "nose", "group": "animals", "on": "nose",
  "parts": [{"shape": "ball", "size": [1.2, 1.2, 1.2], "at": [0, -0.8, 7.6], "color": "#d8121f", "shine": 1}],
  "paint": [{"on": "lips", "color": "#c4203f", "strength": 0.8}],
  "magic": [{"what": "heart", "from": "cheek", "mirror": true, "when": "smile"}]
}
```

## Where things are

Everything is in centimetres on a head that looks at you: right, up, and towards you. Some places on it:

| | right | up | towards |
| --- | --- | --- | --- |
| middle of an eye | 3.2 | 2.6 | 4 |
| tip of the nose | 0 | -1.1 | 7.5 |
| mouth | 0 | -4.4 | 5.9 |
| chin | 0 | -9.4 | 4.3 |
| top of the forehead | 0 | 8.3 | 4.5 |
| ear | 7.7 | 1 | -2.4 |

The head on the screen is measured to match, so a look fits every face. `mirror` adds the same on the other side.

A place can also be named: `forehead`, `brows`, `brow`, `eyes` (between them), `eye`, `nose`, `lip` (over the mouth),
`mouth`, `corner`, `chin`, `jaw`, `cheek`, `temple`, `ear`, or a point of the MediaPipe face mesh, 0 to 467.

`when` waits for an expression: `mouth` (open), `brows` (up), `smile`, `blink`, `wink_left`, `wink_right` (of the
person), `kiss`. Colours are `#rrggbb`. `dye: true` marks what takes the colour a person picks.

## The whole look

| | |
| --- | --- |
| id, group | its name, and one of animals, glasses, hats, makeup, paint, shape, magic, season, colour, room |
| when | the whole look only during an expression |
| on | the place the parts hang on (`eyes`) |
| fit | true: grows with the width of the head |

## parts: solid shapes

The head hides what goes behind it, and light, shadow and reflections come by themselves.

| shape | from |
| --- | --- |
| ball | `size`: its radius each way |
| lathe | `line`: points (distance from the middle, height), turned around as on a potter's wheel |
| tube | `line` in space, `radius` (one, or some along the line), `closed`, `flat` (pressed in depth) |
| plate | `line`: an outline, `thick`, `puff` (swells in the middle), `centre` |

`round` is how soft the line is between its points (6; 1 keeps corners). `size`, `turn` (degrees around right, up and
towards) and `at` place it. `around` repeats it in a circle, `out` away from the middle. `curve` bends it back at the
sides and `lift` up, by a radius.

`color`, and `to` at its top. From 0 to 1: `shine`, `metal`, `glow`, `fuzz` (fur, felt), `clear` (1 is solid, less is
glass). `sway`: centimetres the top is left behind when the head moves; negative for what hangs down.

## paint: on the skin

`on` names a place (`lips`, `brow`, `eye`, `lid`, `upper lash`, `lower lash`, `face`), or `line` has points (right, up)
of an outline. `closed: false` with `width` makes a line, and `taper` thins its ends. `soft` is the width of its edge,
`strength` 0 to 1. Paint never covers the eyes themselves or the inside of the mouth.

`mode`: `tint` (as makeup, the skin shows through), `cover` (as face paint), `soften` (smooths the skin, no colour).

## bends: another shape

`at` a place, `reach` [right, up] in centimetres, `size` (0.45 to 3: 1.5 is half as large again), `move` [right, up],
`mirror`, `when`. Nothing outside the reach moves. A `move` of more than 0.6 of the reach would fold the picture and is refused.

## magic: effects

`what`: `heart`, `star`, `sparkle`, `bubble`, `snow`, `tear`, `confetti`, `note`, `flower`, `kiss`, and `rainbow` and
`fire`, which pour out of the mouth. `from` a place, `area` around it, `when`, `mirror`. `rate` in a second, `size`,
`speed`, `fall` (negative rises), `life` in seconds, `spread` and `angle` in degrees, `color` or `colors`.

## tone: the whole picture

`gray` and `edge` (darker corners) from 0 to 1. `warm`, `contrast` and `bright` from -1 to 1. A look with only a tone
doesn't look for a face at all.

## behind: the room

What happens to all that isn't a person, each from 0 to 1: `clear` (1 takes it away, and whatever is under the camera in
the scene shows), `blur`, `dim` and `gray`. A look with only this doesn't look for a face. Together with parts or paint
those are drawn over it, so a hat is never cut.

```json
{"id": "stage", "group": "room", "behind": {"dim": 0.8, "blur": 0.4}}
```

While the model isn't ready, or after the graphics card failed, everything counts as room: it never shows by accident.
It needs a card with OpenGL 4.3 or Direct3D 11. On another one it's refused with the reason.

## Limits

64 KiB of text, 96 pieces, 60,000 corners, 16 bends and 8 effects in a look, 12 looks at once.

## Bringing a model

On the page any `.glb` will do, whatever its size, place or program: Streamerz keeps the triangles and colours the add-on
draws, puts the middle of the model at zero, makes its largest side 10 cm and seats it on its place with `keys`. Bones
and the model's own movement are left out. `write` with `fit: true` does the same for an assistant.

By hand, export a rigid object as a binary glTF 2 file. Put its origin where the bridge of the glasses
touches the nose. Positions are metres, so a pair of glasses is about 0.14 wide. The look is then
`{"id": "mine", "group": "glasses", "model": "shades.glb", "on": "eyes"}`, with the file beside it. Position, angle,
opacity and size work on it like on any other.

Use one embedded buffer, triangle meshes, float positions and normals, unsigned indices, and the first UV set
(float pairs). Normals are calculated if absent. Material colour, metallic, roughness, occlusion, emission, alpha
and tangent space normal maps are sampled at **vertices** on load. This trades fine texture detail on sparse
surfaces for no extra texture reads while drawing. Export tangents for normal maps. The shader uses the light
level from the face, its room reflection and the depth of the head. A static model gets a soft contact shadow
estimated from its vertices. It cannot see individual hairs.

The first animation loops. Animate translation, rotation or uniform positive scale of a single root with no
initial transform. Use STEP or LINEAR and up to 1024 keys per channel. Put static parts under that root.
Skins, morph targets, separate files, compression and required extensions are unsupported.

Keep the whole animation within 60 cm of its anchor, the GLB under 8 MiB, JSON under 512 KiB, 256 nodes,
24 levels, 60000 vertices and 100000 triangles. Embed at most eight PNG or JPEG images up to 2048 by 2048
and 32 MiB decoded in total. A refused model leaves the previous look on.

## Files, variables and movement

A look is `look.json` in a folder of its own, with the pictures and models it uses beside it.

```json
{
  "id": "orbit", "group": "hats", "on": "forehead",
  "variables": {
    "size": {"min": 0.2, "max": 1.5, "default": 0.65},
    "ink": {"default": "#e9af51"}
  },
  "parts": [
    {"shape": "ball", "size": "$size", "at": [0, 11, 3], "metal": 0.8, "color": "$ink", "sway": 0.4}
  ],
  "keys": [
    {"seconds": 0, "move": [0, 0, 0], "scale": 1},
    {"seconds": 1, "move": [0, 0.5, 0], "scale": 1.1},
    {"seconds": 2, "move": [0, 0, 0], "scale": 1}
  ]
}
```

A reference replaces one value. Numbers have a minimum and maximum. Colours use six hex digits.
Send `values` with the layer to override defaults. A gift can change size by replacing a layer with the same key.
Keys loop, with linear interpolation in seconds. Two equal keys, at 0 and 1, put something in one place without moving it:
the page's sliders and dragging write those. A look that moves by itself is moved whole. Move is in centimetres, scale is uniform and turn is in degrees
about the three axes. Use `when` for expression triggers and `sway` for springs on parts.

For a model use `"model":"shades.glb"`. For a picture use `"image":"ears.png"`. Put files beside the JSON,
with no path or URL. A sprite sheet lays its frames out in one horizontal row. Set `frames` and `fps`.

## A shader for the whole picture

The last active `shader` runs after tone. This example shifts the colour and sweeps a faint band across the picture.

```json
{"shader":{"red":[1.04,0,0,0.02],"blue":[0.05,0,0.95,0],"wave":[6,3,-2,0],"gain":[0.05,0.01,-0.02,-0.12]}}
```

Each of `red`, `green` and `blue` is a row multiplying [red, green, blue, 1]. Missing rows leave their channel alone.
The wave is the sine of the dot product of `wave` and [u, v, seconds, 1], with UVs from 0 to 1. Its amplitude is
the first three values of `gain`. The last adds a multiple of squared distance to the centre. Results stay between
0 and 1 and keep the original alpha. Each row has four numbers from -4 to 4, or -100 to 100 for wave.
The program has a fixed instruction budget. It cannot loop, open other textures or compile driver code.

## Make a one-shot effect

Use `obs_face` with `op: effects` to check the loaded module. `op: effect` with `effect: bonk`
returns a design you can edit. To make one from scratch, start with this request.

```json
{
  "op":"preview_effect",
  "frameMs":460,
  "art":{
    "id":"pop",
    "effect":{"duration":1.5,"impact":0.4,"stars":true},
    "parts":[{"shape":"ball","at":[0,-1,8],"size":2,"color":"#ef235a","shine":1}],
    "keys":[
      {"seconds":0,"move":[-12,6,0],"scale":0.1},
      {"seconds":0.4,"scale":1.3},
      {"seconds":0.6,"scale":1},
      {"seconds":1.5,"move":[13,-5,0],"scale":0.01}
    ],
    "magic":[{"what":"confetti","from":"nose","rate":30,"spread":120}]
  }
}
```

Use `check_effect` with the same art for a check without a picture. The preview uses the mannequin.
Duration is 0.25 to 30 seconds and covers all keys. Impact starts the bend, particle burst and optional
orbiting stars. To use a GLB, replace parts with `"model":"toy.glb"` and include `files` as for a look.
Use `save_effect` with the art and name Pop. The module draws the draft before Streamerz saves it.
The same JSON file can be added with **Import** in OBS's Streamerz gallery.

```json
{"op":"play","camera":"Camera","effect":"own:Pop","size":100,"speed":125}
```

A play lasts once. A new one replaces the previous one. `stop` ends it early and leaves lasting looks on.

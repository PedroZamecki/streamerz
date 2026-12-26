# Face filters

Looks that follow your face on a camera in OBS: hats, glasses, make-up, face paint, animals, effects, funny shapes,
colours, and your own pictures. They work on Windows and Linux, with the graphics chip that is in the processor.

It all happens inside OBS on your computer. Nothing about a face is saved or sent, and nothing works out who it is, how
old they are or anything else about them. Streamerz only hears one word, such as `smile`, and only when one of your
actions waits for it.

## Set it up

1. Connect Streamerz to the OBS on this computer (**Stream Apps**) and have a camera in a scene.
2. Open **Face filters** and press **Install**. Streamerz shows where the add-on goes and asks first. OBS must be closed.
3. Start OBS and press a look.

The add-on is a plugin file of its own (`streamerz-face`, about 7 MB). OBS works the same without it, and to remove it
delete that file from OBS's plugin folder.

## Use it

- Press a look to put it on, and again to take it off. A hat takes the place of a hat, and all else stays, so a crown,
  sunglasses and make-up go together.
- **Adjust** (also in the right-click menu) has the size, the place, the turn, the opacity and, for many looks, the colour.
- **Your own picture** puts a picture file, or an image source of OBS, on any place of the face. A transparent PNG looks
  best, and an animated GIF plays.
- **Faces** is how many people can wear it at once, up to three.
- Some looks wait for you: open your mouth for the rainbow, smile for the hearts, wink for the stars, send a kiss.
- Everything stays on until you take it off or OBS closes. While Streamerz is open it puts it on again when OBS returns.

To make a look of your own, see [Looks of your own](FACE-LOOKS.md).

## In actions

**OBS Studio > Face Filters** has steps to put a look on, take it off, go on to the next one, or show one for some
seconds (for a reward, a gift or a command). The look can be an expression, so `!face cat` works with `%rawInput%`.

The triggers are mouth open, eyebrows raised, smile, blink, wink left, wink right, kiss, face found and face lost. One
that names a camera has that camera followed whenever it shows, also with no look on. The others hear cameras with a look on.

An assistant can do all of it through [MCP](MCP.md) with `obs_face`.

## What it costs

Nothing while nothing is on, while the camera isn't shown, or without the add-on. With something on, one quiet thread of
OBS looks at the camera up to 20 times a second, less often on a slow or busy computer, and less again while nobody is
there. OBS never waits for it: a late answer is only used later.

Measured on a laptop with an Intel i7-1355U and its own graphics (Iris Xe), a drawn head moving, other programs open:

| Camera | On | Processor | Graphics, each picture | Memory |
| --- | --- | --- | --- | --- |
| 720p, 30 a second | make-up | 1.7% | 0.36 ms | 40 MB more |
| | sunglasses | 1.6% | 0.60 ms | 43 MB more |
| | crown, make-up and hearts | 1.9% | 0.88 ms | 64 MB more |
| 1080p, 60 a second | make-up | 1.4% | 0.86 ms | 46 MB more |
| | crown, make-up and hearts | 1.3% | 1.33 ms | 88 MB more |

No picture came late. **Measure** on the page shows what it takes on your computer.

## When something is wrong

| | |
| --- | --- |
| Nothing shows | Is the camera in the scene that is on? Is there light on the face? A face far away or turned to the side is harder to find. |
| It says OBS runs without the add-on | Install it, then restart OBS. |
| The camera isn't in the list | It has to be a camera source in OBS (Video Capture Device, or PipeWire on Linux), not a window or a capture card shown as media. |
| It trembles or lags | More light helps the most. Close what keeps the processor busy: the looks a second go down before OBS slows down. |
| The mark lags behind when moving fast | That is normal: a look takes some milliseconds, and the movement between is guessed. |

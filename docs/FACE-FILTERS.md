# Face filters

Looks that follow your face on a camera in OBS: hats, glasses, make-up, face paint, animals, effects, funny shapes,
colours, your own pictures, and no more room behind you: blurred, dark, grey or gone, with no green screen. They work on Windows and Linux, with the graphics chip that is in the processor.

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
- **Make your own** opens a 3D model (`.glb`) or a picture (`.png`, `.jpg`) and puts it on a drawn head at a size that
  fits. Drag it, change its settings, and press Save: it is then in the gallery, under **Your own**. You can also drop
  the file on the page, or start from any look (right-click it, **Make my own from it**).
- **Ask an assistant**, in there too, opens the chat with the task ready. You see what it makes in the gallery.
- **Share as a file** (right-click one of your own) writes one `.streamerz` file. To open one somebody sent, use
  **Make your own** or drop it on the page. It says what it holds before anything is kept.
- **Picture from OBS**, in there too, puts an image source of OBS or an animated GIF on any place of the face.
- **Faces** is how many people can wear it at once, up to three.
- **Behind you** has the room blurred, dimmed, grey or gone. Gone means whatever is under the camera in the scene shows
  there. If the graphics card ever fails, the whole picture is hidden or blurred until it is back, never your room shown.
  Hands and loose hair can flicker a little, more so in the dark.
- Some looks wait for you: open your mouth for the rainbow, smile for the hearts, wink for the stars, send a kiss.
- Everything stays on until you take it off or OBS closes. While Streamerz is open it puts it on again when OBS returns.

To make a look of your own, see [Looks of your own](FACE-LOOKS.md).

## How it follows you

| | looks for your face | delay of your camera |
| --- | --- | --- |
| **Automatic** | 30 times a second, 15 while you hold still | none |
| **Fastest** | at every picture, up to 60 times a second | none |
| **Lightest** | 10 times a second | none |
| **Glued** | as Fastest | two pictures: 67 ms at 30 a second, 33 ms at 60 |

In the first three a look is guessed a few milliseconds ahead, so it can slip a little when you turn fast. Measured with
a drawn head turning at 60 pictures a second, 960 points wide, it was 3.6 points away on average with Automatic, 3.7 with
Fastest and 1.9 with Glued (3.8 at worst, instead of 18 and 12). Glued shows your camera a little later so both fit. The
sound doesn't wait: give the microphone the same delay in OBS (Advanced Audio Properties, Sync Offset). It is kept for
every camera.

## In actions

**OBS Studio > Face Filters** has steps to put a look on, take it off, go on to the next one, or show one for some
seconds (for a reward, a gift or a command). The look can be an expression, so `!face cat` works with `%rawInput%`.

The triggers are mouth open, eyebrows raised, smile, blink, wink left, wink right, kiss, face found and face lost. One
that names a camera has that camera followed whenever it shows, also with no look on. The others hear cameras with a look on.

An assistant can do all of it through [MCP](MCP.md) with `obs_face`.

## What it costs

Nothing while nothing is on, while the camera isn't shown, or without the add-on. With something on, the graphics card
does nearly all of it: it looks for the face (up to 30 times a second, 15 while you hold still) and draws. Pictures
never leave it. OBS never waits: a late answer is only used later. A card without OpenGL 4.3 or Direct3D 11 leaves the
search to one quiet thread of the processor, which looks less often on a slow or busy computer.

Measured on two laptops with the graphics inside their processors, a drawn head moving. Each is on top of the camera
alone, the processor's of all of its 12 threads:

| Camera | On | Processor | Graphics, each picture |
| --- | --- | --- | --- |
| Linux, i7-1355U, 720p, 30 a second | sunglasses | 0.14% | 2.5 to 5.7 ms |
| | the room blurred or taken away | 0.08% | 3.5 ms |
| Linux, 1080p, 60 a second | sunglasses, crown or make-up | 0.6% | 4 ms |
| | the room blurred or taken away | 0.1% | 1.5 to 3.7 ms |
| Windows, Ryzen 5 5500U, 720p, 30 a second | sunglasses | 0.09% | 4 ms |

No picture came late. **Measure** on the page shows what it takes on your computer.

## When something is wrong

| | |
| --- | --- |
| Nothing shows | Is the camera in the scene that is on? Is there light on the face? A face far away or turned to the side is harder to find. |
| It says OBS runs without the add-on | Install it, then restart OBS. |
| The camera isn't in the list | It has to be a camera source in OBS (Video Capture Device, or PipeWire on Linux), not a window or a capture card shown as media. |
| A 3D model is refused | It says why: too many triangles (100,000 at most), too large (8 MB) or compressed. In Blender, export as glTF Binary (.glb) without compression. Its own movement and bones are left out. |
| It trembles or lags | More light helps the most. Close what keeps the graphics card busy. |
| "This graphics card can't tell people from the room" | **Behind you** needs OpenGL 4.3 or Direct3D 11. |
| The mark lags behind when moving fast | That is normal: a look takes some milliseconds, and the movement between is guessed. |

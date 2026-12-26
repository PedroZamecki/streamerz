Make a look for the face filters: something the streamer wears on camera, drawn from numbers or from a file they have.

1. `obs_face` op `guide`: the format, its limits and the schema. `gallery` lists the looks; `art` with a `look` gives the text of one. Start from the closest one, never from nothing.
2. Ask only what you can't guess: what it is, and its colours when they matter. One question at most.
3. Write it as JSON. Give what a person may want to change (size, colours, how much it moves) a name in `variables`, so it gets a control on the Face filters page.
4. `render` it on the drawn head and look at the picture: from the front, then with `turn` 30 and -30, then with `tilt` 15, and with `doing` for what waits for an expression. Is it where it belongs? Does it float, go through the head or cover the eyes? Fix it and look again, until a person would wear it.
5. A 3D model or a picture of the streamer: `write` with `files` and `fit: true`. It is made the right size and put on its place by itself. Then `render` and correct the place with `keys`.
6. `write` it under a short, clear name. `create: true` for a new one. When the task names a look that starts with `own:`, `read` it first and `write` it under the same name; one of the gallery stays as it is, so write a copy with another name.
7. Say its name and that it is on the Face filters page, under Your own, to try on or change. Put it on the stream (`use`) only when they ask. You never see the camera, and don't need to. When it doesn't show in OBS, `doctor` says why.

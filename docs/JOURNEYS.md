# Test a change as a streamer

On Linux, build with `cargo build --profile fast --features dev-ui`. Install Xvfb, xdotool,
Pillow and Tesseract with English data. Run from the repository root.

```sh
python3 -P dev/journeys.py run
python3 -P dev/journeys.py run face-failure command
python3 -P dev/journeys.py status
```

Each run prints the path to its own `target/journeys/<run>/index.html`. Open that file,
compare every picture with the sentence beside it and click through to full size for
text. Each walk also has a `sheet.png`. Read `runtime.log` when a check fails.
Use `--jobs 1` before `run` to investigate a slow response without competing windows.
Use `--desktop hyprland`, `sway`, `scaled` (Sway at 150%) or `composite` (X11 with see-through windows) for the desktops
besides plain X11, for example `--desktop hyprland run windows`.
Use the same `--out DIR` before each command to keep the reports somewhere else.

**Judge the latest pictures** even when the automatic checks pass. Record what you saw.
For example, if the instructions assume OBS is installed, run
`python3 -P dev/journeys.py judge face-absent bad "It asks me to open an app I do not have."`
Use `ok` and a reason when the pictures match. A changed picture or step invalidates the
previous judgement. A good visual verdict cannot erase a failed check.

## Walks with a real OBS

`make`, `make-picture`, `make-share` and `make-failure` (a look of your own) use a private OBS with the real add-on, on a camera that
shows a drawn head. They are left out unless `STREAMERZ_FACE_BUILD` names a build of streamerz-obs with
`STREAMERZ_FACE` and `STREAMERZ_OBS_TEST` (see `dev/test-face-module.py`). `STREAMERZ_GLB` puts on another model.

```sh
STREAMERZ_FACE_BUILD=../streamerz-obs/build python3 -P dev/journeys.py --jobs 1 run make
```

## Add a walk

1. Add a function under `dev/journeys/` and register it in `JOURNEYS` in `dev/journeys.py`.
   Start with `w.start(setup=True)` for first use. Each process has its own home, display
   and ports. The fake OBS and chat provide outside events. The face builder writes a
   stand-in file for fake OBS. These tests never open a camera of the computer.
2. Describe the start with `w.observe`. For example,
   `w.click("Commands", "Built-in commands and Add are visible.", "Add")` clicks the visible
   label with the mouse and waits for the Add control. Use `w.type` for keyboard input.
   Give each step a visible outcome and a bounded completion check. Read state only to
   verify an outcome. Never issue an API command to perform a person's action.
3. Explain any expected warning with a narrow pattern in `w.expected`. Check the
   instruction and the actual Log entry on failure. The runner checks for pixel changes
   within 200 ms, clipped controls, unexpected log entries, crashes and surviving children.
   A pixel change alone cannot tell you whether the right thing happened.
4. Review the pictures, record the verdict and show the changed steps to the user.

## Next walks, in order

1. Read floating chat over a game, move it, lock it, close it and recover a lost window.
2. Check mic levels, switch scenes, start and stop a stream, recover after losing OBS.
3. Reconnect an expired chat login, moderate a message and undo a timeout.
4. Test an alert, redeem a reward and confirm it fires just once after reconnecting.
5. Change a schedule or timer, back up settings and restore them on another computer.

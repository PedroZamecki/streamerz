# The Streamerz module for OBS

An optional OBS module that answers a few requests on the OBS connection Streamerz
already has (the `streamerz` vendor of obs-websocket). It opens no port and runs
nothing until Streamerz asks. It does five things:

- **Scene links that OBS switches itself.** With Aitum Vertical, linking a main
  scene to a vertical one writes Aitum's own link (the same as its Link box), so
  OBS switches the vertical canvas the moment the main scene changes, with no wait,
  even with Streamerz closed. Without the module, Streamerz keeps the link and
  switches Aitum on OBS's event, which takes a request and only works while it runs.
- **OBS's own picture on the Stream page.** OBS copies the picture it just made, small, on the graphics card it
  already uses, and Streamerz shows that same copy: on Linux it never leaves the card, elsewhere it goes through
  shared memory. Nothing is encoded, sent or drawn a second time, so what you see is what OBS makes, 3D overlays
  included. It stops when the page isn't on screen. Without the module (or with OBS on another computer) Streamerz
  asks for 5 screenshots a second.
- **Aitum's lists, up to date.** Vertical scenes made in Streamerz show in Aitum's dock at once. With module 1.0.0
  they needed an OBS restart.
- **Transitions.** Adding, changing and removing them, which OBS's own connection can't do.
- **Finding expensive sources.** A one-second profile of what OBS spends on each
  source and filter.

## Install from Streamerz

Open **Stream > OBS Plugin Doctor**. Choose **Install module** or **Update module**.
Review the plugin file, then confirm in the Streamerz window. This works with
OBS closed. Only a signed release of the Streamerz module is installed, and your
scenes, outputs and OBS settings stay the same. The **Add-ons** page shows the
installed, running and latest versions, and can undo an update.

- Start OBS, or restart it when streams, recordings and other outputs are idle.
  Streamerz never closes OBS. It checks the loaded build on your next connection.
  Use **Check again** after manual changes. If OBS skips the module, check its
  Plugin Manager and start outside Safe Mode.
- On native Linux the file goes under
  `$XDG_CONFIG_HOME/obs-studio/plugins/streamerz-obs/bin/64bit` (normally
  `~/.config/obs-studio/plugins/streamerz-obs/bin/64bit`). On Windows the shared
  folder is `%ProgramData%\obs-studio\plugins\streamerz-obs\bin\64bit`.
  You need write access. Close OBS before replacing a loaded Windows DLL.
- Before updating, Streamerz keeps the previous binary and any old
  `streamerz-profiler` binary in `streamerz-backups` alongside `plugins`.
  To roll back, close OBS, move the new binary out of the plugins folder and
  put the saved binary back in the matching plugin folder under its original
  filename, removing the backup's UUID prefix. Load only one module at a time.
- The release installer supports a single native x86-64 OBS 32 or 33 installation.
  Open OBS once so it can save its version. For a remote connection, use Streamerz
  on the OBS computer. Multiple installations, portable mode and sandboxes need
  manual setup. The doctor still checks live capabilities over WebSocket.

## Development builds

A development build of Streamerz never takes the released module. It uses the newest build in the `streamerz-obs`
folder beside this repository, unsigned, and the **Add-ons** page says so. **Build again** there builds it. A new
build replaces the module in OBS by itself, with a backup, and runs the next time OBS opens. See
"Add-ons in development" in [DEVELOPING.md](../DEVELOPING.md).

## Its own repository

The module lives in [streamerz-obs](https://github.com/PedroZamecki/streamerz-obs), with its build, its tests in
an isolated libobs, its requests (`docs/PROTOCOL.md` there) and manual installation steps. Each release carries a
`component.json` and a `SHA256SUMS` signed with that repository's key, pinned here in
`assets/component-keys.json`. Streamerz downloads the newest one that fits (`src/addons.rs`), checks it, keeps the
two newest in the `addons` folder beside its settings and puts one in place after you confirm.

To uninstall, close OBS and remove the `streamerz-obs` folder. Links already
written stay in OBS as Aitum's own (unlink them first to remove them). This path
applies to native 64-bit Linux packages. Sandboxed builds use their own plugin paths.

## Scene links

Aitum keeps a link on the main scene, in that scene's settings, as
`"canvas": [{"width": 1080, "height": 1920, "scene": "Vertical Game"}]`: the
vertical canvas's size and its scene's name. It applies it when the main program
scene changes or a transition starts, and renames it with the scene. The module
writes exactly that, on OBS's UI thread where Aitum reads and writes it too, and
says back what OBS now holds:

- `scene_links` with `width` and `height`: the main scenes linked on a vertical
  canvas of that size, as `sceneUuid`, `sceneName` and `scene` (the vertical name).
- `scene_link` with `sceneUuid` (a main scene), `width`, `height` and `scene` (the
  vertical scene's name, empty to unlink). It refuses a scene that isn't on the
  main canvas (`no_scene`) and a vertical scene that isn't on a canvas of that size
  (`no_vertical`), changing nothing. Links to other canvas sizes are kept.

Streamerz reads the links with the studio and shows them as OBS's own
(`native: true` in `sceneLinks`). Linking from the Stream page, `scene.link` or a
whole-look build writes them through the module when it is there; if OBS refuses,
Streamerz keeps the link itself. Links Streamerz kept before the module was
installed keep working. In Linked scenes, choose **Save in OBS** beside an
existing local link to transfer it. Right-click a scene and use **Linked scenes** to link it with a check
beside each scene, as Aitum's own menu does. After a change the module asks Aitum to show it at once. The module checks for conflicts on the OBS
UI thread. A conflicting OBS edit leaves both links intact.

## Transitions

**Transitions** at the top of the Stream page lists the ones in OBS, with the one in use and its time. Right-click
a main scene for **Transition**, to give that scene its own. **New stinger** makes an animated one from a style,
three colours, words, a picture and a sound, and shows its frames before anything is added. **Use a video** takes a
file you have.

A stinger is a page drawn frame by frame in a hidden Chromium browser and saved as a WebM with transparency (VP9),
at the canvas's size. OBS plays the file: nothing of Streamerz runs during the transition. The files stay in
the `stingers` folder beside your settings, and editing one there makes it again.

The vertical canvas of Aitum Vertical has transitions of its own. With **Use the same transition on the vertical
canvas** on, picking or adding one does the same there, and a new stinger gets a second film as tall as that canvas.
One made before gets it with **Use there too**. OBS refuses changes there while Aitum streams or records.

## Films in the place of pages

A browser source works all the time, even for a background that only goes round. **Make OBS lighter** (the menu at the
top of the Stream page, or the assistant) looks at each overlay page OBS shows. One that nothing can change (no chat,
events, clock, network or media) is drawn once in a hidden Chromium browser and becomes a film that loops, or a picture
when it never moves. It takes the page's name, place, size and filters on every canvas. The page stays in the scene,
hidden and not loaded, as "Name (page)", so **Put it back** is exact.

With the module, OBS plays the film as the source **Streamerz film** (`streamerz_film`): its pictures are kept the way
graphics cards read them, so nothing is decoded, and it may be see-through. Without it, a film is an H.264 video and
see-through ones stay pages. A film with a sound (rare, asked for through the assistant) is always a video.

The films are in `films` beside your settings, with what was done in `made.json`. When an overlay changes, the page says
that its film shows the older look, and **Make it again** draws it anew. Nothing is done while OBS is live or
recording. If you remove the module, put the pages back first: OBS shows nothing for a source it doesn't know.

## Interpret a sample

- At 60 FPS each frame has about 16.7 ms. A row is flagged when its CPU or GPU
  time uses at least a quarter of the OBS frame interval. This is a lead to
  investigate. Rendering and GPU work can overlap, so avoid adding these values.
- CPU time includes the source's update and render calls. GPU timing is available
  with supported counters. New GPU timing sessions use Direct3D 11. Linux OpenGL
  can return no GPU timing. Missing readings stay blank.
- OBS measures shared sources across their render passes. A source can appear on
  both canvases. A synchronous filter's additional cost is estimated by subtracting
  the time spent rendering its target. Effects that perform several passes can
  overlap. Compare before and after measurements.
- OBS timers cover work inside the OBS frame. Separate browser processes, decoder
  threads, individual elements inside a page, memory use and system-wide CPU
  percentages are outside this measurement. Keep chat and alerts in separate
  sources to compare their render times.
- The module returns up to 512 public inputs, groups and enabled filters combined.
  Streamerz keeps the highest 128 readings and marks incomplete reports. It
  returns source and filter names, timing data and the frame budget. It never
  requests settings or screenshots to profile sources.

## Access from MCP

Read `studio.module` from `stream_studio`. The `doctor.module` action refreshes
local installation status. `doctor.install` requests a private review in the
desktop window. The caller cannot specify a binary or destination or approve
its own request. `doctor.check` refreshes the connected vendor capabilities.
Check `loadedVersion`, `profiling`, `links` and `adopt` separately from `installed`.

Call `stream_action` with `action: "studio.profile"` and the current
`connectionId` and `generation` in `value`. A ready report includes
`budgetMs`, `measuredAt` (Unix milliseconds), `truncated` and rows sorted by
the larger of `cpuMs` and `gpuMs`. Each row includes a source name, a filter
name (empty for sources), `tickMs` (already in CPU time) and `heavy`.
The latest report is also available as `studio.profile` in the Stream view.
A missing module returns `missing`. An unsuccessful measurement returns
`failed`. Report the limitation and never substitute OBS's overall statistics.

The module accepts `profile_begin` and a single `profile_read` with the
returned token after one second. An existing session with results is read
directly. OBS shares one set of profiler switches. Avoid opening or closing
another profiler during the one-second sample. A dropped request automatically
stops sampling on the first OBS video tick after four seconds.

## Face filters (1.17.0)

The camera filter lives in its own optional OBS plugin, `streamerz-face`. Its inference
backend runs locally. A build without one says so before reading any camera. The ordinary
module never loads it. Choosing **Install** in **Settings > Add-ons > Face filters** asks
in the window before downloading the filter. It uses the OBS release signature and its
own plugin folder. Close OBS before approving the file change. Restart OBS when ready.

Connect to OBS on this computer. **Find cameras** reads input names and kinds. Pick an
existing camera and a preset. The effect follows this camera in all scenes where it is used.
Choose a picture already in OBS as an image source to pin it to a landmark. Adjust size,
offset, angle, tint, opacity, number of faces and time. **Measure** reads the last worker
time and target sample rate. This excludes the GPU and other OBS work. Use OBS's Virtual
Camera if another program needs the result.

Camera frames, landmark positions and expression scores stay in OBS memory. OBS can still
stream or record the filtered picture as usual. Enabled action triggers request only the
corresponding edges and camera name when applying a preset. Apply again after changing
triggers. The selection lasts for this OBS session, or until its time ends or it is removed.
Previews use only the synthetic test head, including in MCP.

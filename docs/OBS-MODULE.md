# The Streamerz module for OBS

An optional OBS module that answers a few requests on the OBS connection Streamerz
already has (the `streamerz` vendor of obs-websocket). It opens no port and runs
nothing until Streamerz asks. It does two things:

- **Scene links that OBS switches itself.** With Aitum Vertical, linking a main
  scene to a vertical one writes Aitum's own link (the same as its Link box), so
  OBS switches the vertical canvas the moment the main scene changes, with no wait,
  even with Streamerz closed. Without the module, Streamerz keeps the link and
  switches Aitum on OBS's event, which takes a request and only works while it runs.
- **Finding expensive sources.** A one-second profile of what OBS spends on each
  source and filter.

## Install from Streamerz

Open **Stream > OBS Plugin Doctor**. Choose **Install module** or **Update module**.
Review the plugin file, then confirm in the Streamerz window. This works with
OBS closed. Only the bundled Streamerz module is installed. The installer never
downloads code or changes your scenes, outputs or OBS settings.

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

## Build the module

A native Linux build with the OBS development files available via pkg-config
includes the module automatically. The minimum OBS version then matches the
installed SDK. Set `STREAMERZ_OBS_SDK=1` for a release build on Windows or Linux
to compile against pinned OBS 32.0.0 and obs-websocket 5.7.6 headers. This needs
CMake, network access at build time and libsimde-dev on Linux. Packaging fails
if the module cannot be bundled. Other development builds work without it.

### Manual installation on desktop Linux

Use the development files for the installed OBS version, including
`obs-websocket-api.h`, CMake and a C++17 compiler. The module was tested with
OBS 33.0.3, obs-websocket 5.7.6 and Aitum Vertical 1.6.7. Scene links need OBS 31
or newer (canvases). From the repository root, build the module and install it
for your account with OBS closed.

```sh
cmake -S plugins/obs -B target/obs -DCMAKE_BUILD_TYPE=Release
cmake --build target/obs
install -Dm755 target/obs/streamerz-obs.so \
  "${XDG_CONFIG_HOME:-$HOME/.config}/obs-studio/plugins/streamerz-obs/bin/64bit/streamerz-obs.so"
```

Start OBS and connect Streamerz to it. Keep WebSocket authentication enabled.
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
existing local link to transfer it. The module checks for conflicts on the OBS
UI thread. A conflicting OBS edit leaves both links intact.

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

## Test the module

Two standalone fixtures use an isolated libobs context. The profiler one has a
render source and a filter of known cost, and checks overlapping requests, invalid
tokens, an existing profiler and cleanup after disconnection. The links one has a
main scene and a vertical canvas, and checks Aitum's format, one entry per canvas
size, refusals that write nothing, and unlinking. On Linux they need X11, Xvfb and
Mesa software rendering.

```sh
cmake -S plugins/obs -B target/obs -DSTREAMERZ_OBS_TEST=ON
cmake --build target/obs
env -u WAYLAND_DISPLAY LIBGL_ALWAYS_SOFTWARE=1 xvfb-run -a target/obs/profiler-test
env -u WAYLAND_DISPLAY LIBGL_ALWAYS_SOFTWARE=1 xvfb-run -a target/obs/links-test
cargo test --bin Streamerz -- obs_studio
```

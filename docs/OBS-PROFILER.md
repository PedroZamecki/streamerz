# Find expensive OBS sources

Open Stream Studio and request a profile while OBS is rendering the scene you want
to check. Streamerz measures once. No output needs to start. Make one change at a
time, then measure the same scene again. Try reducing a browser source's size or
frame rate, or disabling an expensive effect in an off-air test scene. A filter on
a shared source affects every scene that uses it.

The optional Streamerz Profiler module uses the same
[OBS timing counters](https://github.com/obsproject/obs-studio/blob/33.0.3/libobs/util/source-profiler.h)
as [Source Profiler](https://github.com/exeldro/obs-source-profiler). Source
Profiler gives you an OBS Tools window. Streamerz Profiler supplies a WebSocket
request so Streamerz can show the readings. Either works independently.

## Install on desktop Linux

Use the development files for the installed OBS version, including
`obs-websocket-api.h`, CMake and a C++17 compiler. The module was tested with
OBS 33.0.3 and obs-websocket 5.7.6. From the repository root, build the module
and install it for your account with OBS closed.

```sh
cmake -S plugins/obs-profiler -B target/obs-profiler -DCMAKE_BUILD_TYPE=Release
cmake --build target/obs-profiler
install -Dm755 target/obs-profiler/streamerz-profiler.so \
  "${XDG_CONFIG_HOME:-$HOME/.config}/obs-studio/plugins/streamerz-profiler/bin/64bit/streamerz-profiler.so"
```

Start OBS and connect Streamerz to it. Keep WebSocket authentication enabled.
The module uses that existing connection. It opens no listening port. To uninstall,
close OBS and remove just the installed module file. This path applies to native
64-bit Linux packages. Sandboxed builds use their own plugin paths.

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

Call `stream_action` with `action: "studio.profile"` and the current
`connectionId` and `generation` in `value`. A ready report includes
`budgetMs`, `measuredAt` (Unix milliseconds), `truncated` and rows sorted by
the larger of `cpuMs` and `gpuMs`. Each row includes a source name, a filter
name (empty for sources), `tickMs` (already in CPU time) and `heavy`.
The latest report is also available as `studio.profile` in the Stream view.
A missing module returns `missing`. An unsuccessful measurement returns
`failed`. Report the limitation and never substitute OBS's overall statistics.

The `streamerz-profiler` vendor accepts `begin` and a single `read` with the
returned token after one second. An existing session with results is read
directly. OBS shares one set of profiler switches. Avoid opening or closing
another profiler during the one-second sample. A dropped request automatically
stops sampling on the first OBS video tick after four seconds.

## Test the adapter

The standalone fixture uses an isolated libobs context with a render source
and a filter of known cost. It also checks overlapping requests, invalid tokens,
an existing profiler and cleanup after disconnection. On Linux it needs X11,
Xvfb and Mesa software rendering.

```sh
cmake -S plugins/obs-profiler -B target/obs-profiler -DSTREAMERZ_PROFILER_TEST=ON
cmake --build target/obs-profiler
env -u WAYLAND_DISPLAY LIBGL_ALWAYS_SOFTWARE=1 xvfb-run -a target/obs-profiler/profiler-test
cargo test --bin Streamerz -- obs_studio::profiler
```

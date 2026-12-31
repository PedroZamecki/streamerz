# Testing

How Streamerz is tested: every trigger, sub-action and request, on Linux and Windows. The goal is simple:
nothing in `crates/streamerz-schema/src/types.rs` ships without a test that runs it, or a written reason why it can't.

## What "tested" means

| item | tested when |
|---|---|
| sub-action | a scenario runs it and checks what came of it: the request it made (Helix, OBS, Kick, YouTube, Streamlabs, Spotify), the chat it sent, the arguments or globals it set, or the log line it wrote |
| trigger | a scenario feeds the platform's own payload (EventSub, Pusher, InnerTube, obs-websocket, webhook JSON...) through the real parser, and checks the trigger fired once with its documented arguments |
| request | the WebSocket, HTTP or UDP request answers the same shape as the real Streamer.bot |
| page | the smoke visits it, narrow and wide, with no crash and a screenshot |

## Layers

### 1. Unit tests (`cargo test`)

Parsers, formatting, math, storage, secrets, servers, pages and forms. Every bug fixed adds one. `core/boundary.rs` fails when
the core imports a toolkit, or when code connects, listens, watches or writes a file without the shared parts that recover.

A test program run by hand needs `RUST_MIN_STACK=8388608`; Cargo sets it from `.cargo/config.toml`.

### 2. Conformance scenarios (`tests/scenarios`, headless)

The scenario runner (`src/scenario.rs`) runs actions on the real engine with no window and nothing sent.
It has:

- **Fake connectors** (`fakes` in a scenario): Twitch, Kick, YouTube, TikTok, OBS, Streamlabs Desktop and
  Spotify, each a stand-in for the real handle that keeps every request and answers from the scenario's
  table (`"GET users": {...}`). `expect.calls` checks the requests, in order, by partial match.
- **Platform events** (`{"event": {"platform": "twitch", "type": "channel.follow", "data": {...}}}`): the
  payload goes through the platform's real handler (`twitch::handle_notification`,
  `kick::handle_kick_event`, `youtube::handle_innertube_actions`, the OBS message handler,
  `donations::handle_*`, `tiktok::handle_tiktok_event`), so a trigger test proves the parsing, not only
  the action matching.
- **Arguments** (`expect.args`): what an action's last run had in its arguments, to check the variables a
  trigger or a sub-action sets.
- **The ratchet** (`every_code_is_tested_or_excluded`): every code in `TRIGGERS` and `SUB_ACTIONS` is used
  by some scenario, or listed in `tests/excluded.json` with its reason (out of scope, needs
  hardware...). A new code with neither fails `cargo test`. The excluded list only shrinks.

One file per area: `core`, `logic`, `globals`, `commands`, `twitch-*`, `obs`, `kick`, `youtube`,
`tiktok`, `streamlabs-desktop`, `donations`, `webhooks`, `files`, `quotes`, `spotify`, `servers`.

They run:

- on Linux: `cargo test scenarios` (the `lint` workflow);
- on Windows: `Streamerz.exe --scenario tests/scenarios` in the Windows build job (real Windows), and under
  Wine locally;
- from an MCP client: the `run_scenario` tool.

### 3. Protocol parity with Streamer.bot (`dev/sb.sh`, `dev/sb-oracle.py`, `dev/sb-probe.py`)

The real Streamer.bot runs under system Wine (`dev/sb.sh`, ws://127.0.0.1:8080; Proton crashes it).
`dev/sb-oracle.py` imports actions into it and reads back what it kept (which triggers it drops),
`dev/sb-probe.py` subscribes to its Raw Action events to capture the exact arguments a trigger passes, and
both talk to Streamerz (8090) the same way to compare. Back up its `data/` folder first and put it back
after; nothing read from it goes in the repo.

### 4. UI smoke (`dev/ui-smoke.py`)

Every page, narrow and wide, right-click menus, the user card, with screenshots and a crash check:

- Linux: the `dev-ui` build (`cargo build --profile fast --features dev-ui`) on Xvfb (`DISPLAY=:99`);
- Windows: `Streamerz.exe` under Wine on the same display (`dev/ui-smoke.py EXE --wine`, or `dev/windows.sh smoke`).
- Windows itself: `python -X utf8 dev/ui-smoke.py target\fast\Streamerz.exe` (needs Pillow). Clicks and keys go through
  the window's own input (`--own-input` does the same on Linux), so the mouse stays with whoever uses the computer.
  `dev/windows-cost.py` measures the window there, and `dev/windows-crash.py` crashes a release build and checks that it
  comes back. `dev/windows-stream.py` opens the Stream page beside a private OBS, with the OBS module and without it, and
  measures both. All three keep their settings in a temporary folder.

The smoke fixtures turn Desktop colours off, so screenshots show Streamerz's own colours whatever the
desktop's theme is.

### 4b. Desktop theme (`dev/theme-check.py`)

The window follows the desktop's look, live, on X11 (Xvfb) and Wayland (headless sway), each on its own
display, D-Bus (`dev/fake-portal.py` stands in for the portal) and folders, so the real desktop is never
touched: an Omarchy palette, a live switch to a light Omarchy theme, the portal's accent, high contrast,
reduced motion, Desktop colours off and a forced theme. Every colour the renderer paints with is read back
(`ui theme`) and checked for WCAG contrast, each step is saved as a screenshot, and the idle window must stay
asleep (at most 2 renderer wakeups a second and 0.5% CPU). Run it after `cargo build --profile fast
--features dev-ui`: `python3 -P dev/theme-check.py` (needs Xvfb, sway, dbus-daemon and python3-gi).

### 5. Live checks

A run with `STREAMERZ_DEV=1` works on a copy of the settings that goes when it ends, and keeps chat instead of sending it.
Overlays and files made in it are kept in `dev-kept/<time>/groups` beside the settings it came from, for the last five runs.

- `dev/stress.py` reads the busiest public chats and compares what Streamerz delivers with what the platforms say.
- `node dev/stream-check.mjs` compares the Stream page with the platforms' own answers. It only reads.
- `dev/test-obs-outputs.py`, `dev/test-obs-module.py` and `dev/test-lighter.py` start an OBS of their own.
- Overlays, events, emotes and the rest go through the MCP tools.

What changes a channel (ads, raids, bans, polls, predictions, title) runs only on the test account, by hand. What nobody has
checked on the real thing yet is in [UNTESTED.md](UNTESTED.md).

### 6. Budget (`dev/hidden.py`, `dev/busy.py`, `dev/torture.py`)

How to measure, and what was measured, is in [PERFORMANCE.md](PERFORMANCE.md).

Hidden RSS and idle CPU before and after, in the PR: `dev/hidden.py` measures the last release and this one
side by side (alone, with OBS connected, with only Kick on) and prints the table. The build under test needs
`STREAMERZ_VERSION` set: `STREAMERZ_VERSION=v1.17.0 cargo build --release`. Fakes and scenarios are never part of a normal start:
they cost nothing when the app runs.

`dev/busy.py` compares the same two builds at work: the start, the CPU and the longest wait of a message, and
what reaches the disk, in a new chat and with 20,000 people saved. Compare release builds only: a test build
is optimised differently, and its gains can be gone in the real one.

`dev/torture.py BINARY` (a release build with `--features dev-ui`) runs everything at once in cycles of load and a quiet minute: chat on the four
platforms with emotes and a growing community, 200 commands, timers, queues, events, clients that subscribe
(two never read), connect and leave, DoAction over WebSocket and HTTP, and the window switching pages and
closing. It samples memory and CPU of the program and the window every second and writes `summary.json`:
memory left after each quiet minute should stay level, and a slope is a leak. `--regulars` keeps the same
4000 viewers (500 for each of the 8 chatters: what still grows is a leak, not the community), `--hidden` leaves the window closed,
`--server-only` gives only what Streamer.bot can take too, `--streamerbot` gives that load to the real
one for comparison, and `--no-stall` makes every subscriber read. The quiet minute still runs five timers
a second: the window should stay near 0% CPU then on any page but Globals.

### 7. Recovery (`dev/crash.py`, `dev/windows-crash.py`)

`python3 -P dev/crash.py target/release/Streamerz` crashes a release build in its own folder and checks that it comes back
hidden with OBS connected, stays closed after too many crashes, and stays closed when asked to quit. About a minute.
`dev/pretend-agent.py` fails on purpose when the request says `drop`, `limit`, `stuck` or `die`, so everything about Ask AI's
recovery can be tried with no provider and no cost. The rules are in [RECOVERY.md](RECOVERY.md).

### 8. Overlays

- `node --test dev/overlays-client.test.mjs dev/overlays-examples.test.mjs`: the page's script and the examples, with no
  browser.
- `node dev/test-overlays.mjs` and `node dev/test-examples.mjs`: an instance of their own (WebSocket 8095, HTTP 7495) and a
  headless Chromium. Every example is installed, its settings tried, and its pages photographed normal and narrow.
  `LOOK="Curtain Call"` opens one look alone. `PART=sets` or `PART=widgets` does half, so two instances can share the work (`STREAMERZ_TEST_WS`, `STREAMERZ_TEST_HTTP`).
- `node dev/test-subathon-overlay.cjs`: the subathon's clock.

### 9. With the other repositories

`python3 -P dev/verify-contracts.py` checks what the website, the extension, the relay and the OBS module agree on with
Streamerz, when they are in the folders beside this one. The website runs the real desktop too: in `streamerz-web`, with local
Supabase running, `npm run test:integration` takes `STREAMERZ_TEST_BINARY` (a build), and `STREAMERZ_SETUP_TEST` and
`STREAMERZ_KICK_TEST` (the path of the test program `cargo test --bin Streamerz --no-run` prints).

## Linux input

`python3 -P dev/linux-input.py [target/fast/Streamerz]` runs the binary as an X11 session on the hidden
display and has xdotool press a grabbed combination (with NumLock on and off) and click every button: Key
Press, Mouse Click, its Button filter, double clicks, the pointer's place and the wheel (not a click). On
Wayland the devices are read instead; `devinput.rs`'s tests feed its reader through a FIFO, and the rest is
in [UNTESTED.md](UNTESTED.md).

## Windows under Wine

### The window under Wine

Stock Wine cannot run the window: it stubs `IDWriteFontSet::GetMatchingFonts` (no font resolves) and
the Direct Manipulation classes (GPUI fails window creation), and the current Wine master (11.21) still does.
`dev/wine/build.sh` builds Wine 11.20 with `dev/wine/gpui-support.patch` (about five minutes, no root, clang
only, in `/tmp/streamerz-wine`). Run the smoke with it, a prefix of its own and Noto Sans and Liberation Sans
copied into the prefix's `drive_c/windows/Fonts`:

    WINESERVER=/tmp/streamerz-wine/full/server/wineserver env -u WAYLAND_DISPLAY DISPLAY=:99 \
      python3 -P dev/ui-smoke.py <Streamerz.exe> --wine --wine-bin /tmp/streamerz-wine/full/wine \
      --wine-prefix target/ui-wine-patched

The smoke sets `GPUI_DISABLE_DIRECT_COMPOSITION` for Wine (upstream stubs the composition swap chain) and
resizes through the app's `resize` dev command, since a bare Xvfb never tells Wine about X resizes. Compare its
captures with the Linux run's: same sizes, text differs only by font face (Wine has no Segoe UI).

`dev/windows.sh` cross-builds `Streamerz.exe` (cargo-xwin, MSVC, static runtime, the `fast` profile), then runs it
under Wine on the hidden display. A release build needs Windows' own shader compiler: only Windows or the CI makes one.

- `dev/windows.sh tests`: every unit test, built for Windows (Windows-only ones included: DPAPI, the Run key,
  Toolhelp, error texts), in a prefix of its own (`/tmp/szwinetest`);
- `dev/windows.sh scenarios`: every scenario on the exe;
- `dev/windows.sh smoke`: `dev/ui-smoke.py --wine`, every page, ending with the session's end (`wineboot -e`,
  which sends `WM_ENDSESSION`);
- `dev/windows.sh live`: `dev/windows-live.py`, the OS paths the scenarios fake, made real: RegisterHotKey
  from the keyboard and from Keyboard Press (SendInput), the low-level mouse hook, the clipboard listener
  (text copied in Notepad), Toolhelp (a program started from outside), winmm MIDI out and back in (through
  ALSA's "Midi Through", which Wine shows as a device), WinRT toasts, SAPI, the media session, Run a
  Program's output, the tray, and the system's language and light or dark theme from the registry. With
  `SZ_ONLINE="twitch:CHANNEL kick:CHANNEL youtube:@HANDLE"` it also reads live chats through the exe's own
  sockets and TLS (development mode sends nothing). Use a scratch prefix (`WINEPREFIX=/tmp/szwine`, the
  default): it changes the registry.

What Wine can't show, left to a real Windows box (all of it, and everything else not tested yet, is in
[UNTESTED.md](UNTESTED.md), for anyone who can try it):

- the media session (Spotify local): Wine has no `GlobalSystemMediaTransportControlsSessionManager`;
- a toast's look and its click (Toast Clicked): Wine accepts the toast but shows nothing to click;
- subfolders that already exist when a File Watcher starts: Wine watches only those made later (Windows
  watches both; the unit test skips that one check under Wine);
- DPAPI and the Run key work under Wine, but only Windows proves them; the Windows CI job runs the DPAPI,
  storage and instance tests and the scenarios on real Windows.

Wine's own bug: a hotkey registered for a thread (no window) crashes wineserver when SendInput presses it.
Hotkeys are registered on a message-only window instead, which Windows treats the same.

## Writing a scenario

A scenario is JSON (see the top of `src/scenario.rs` for every key). What it can do:

- steps: `run` an action, `fire` a trigger, `chat` as a viewer, `event` (a platform's raw payload through its
  real handler), `request` (a WebSocket request, with the `reply` it must give), `app` (what the window or
  an OS hook does: started, test, addGroup, removeGroup, setGlobal, deleteGlobal, watchers, hotkey, mouse,
  midi, speech, clipboard, toastClicked, webhook), `wait`;
  a step can say how many actions it starts (`ran`) or that it must fail (`error`);
- `fakes`: twitch, kick, youtube, obs, streamlabsDesktop, spotify, http and ai (`"ask"`, what an agent would
  answer Ask AI), answered from a table
  (`{"$seq": [a, b]}` for answers that change, `{"error": "..."}` for a failure);
- placeholders: `{tmp}` (a folder of its own), `{http}` (the local web server); `"only": "linux"` or
  `"windows"`;
  `"debug": true` for debug lines;
- `expect`: chat, log, notLog, calls, notCalls, runs (actions with their start and end arguments),
  globals, config.

`python3 -P dev/scenario-todo.py` takes what scenarios now cover off the todo list and says what's left.

## The scripts in `dev/`

Each one says how to use it at its top. Python ones run with `python3 -P`: `dev/locale.py` would stand in for Python's own
module otherwise. "Display" needs a hidden X display.

| Script | What it does | Needs |
|---|---|---|
| `check.py` | Every shared check, side by side: `--fast`, `--release`, `--windows` | |
| `test-suite.py` | The quick suites (js, python, contracts, obs) in parallel, with times | |
| `scan_secrets.py` | Secrets in the staged changes, or in the whole history with `--history` | |
| `locale.py` | Checks the languages, or starts a new one | |
| `verify-contracts.py`, `sync-extension.py` | What this repository and the others agree on; the bundled extensions | Their folders |
| `hidden.py` | Hidden memory and idle CPU of release builds, side by side | Display |
| `busy.py` | A start and a busy chat of release builds, side by side | Display |
| `memory.py` | What holds memory in a long chat, with Heaptrack if asked | Display |
| `torture.py` | Everything at once in cycles, to see leaks | Display |
| `stress.py` | The busiest public chats against two independent readers | Network |
| `crash.py` | Crashes a release build and sees it come back | Display |
| `face-page.py` | The Face filters page beside a stand-in OBS: looks on and off, their options, OBS closing and coming back | Display, `dev-ui` build; or Windows |
| `looks.py` | Pictures of the full-canvas looks as this computer's own browser draws them | A browser; Linux or Windows |
| `test-face-module.py` | The face filters end to end: Streamerz, a private OBS and the real add-on on a camera with a drawn head, and OBS crashing in the middle | OBS, a streamerz-obs test build |
| `face-sync.py` | Whether the voice stays with the lips under a face filter: a private OBS records a head that speaks, and the recording is measured. `--shake` changes the filter hundreds of times | OBS, ffmpeg, PipeWire, sway or Xvfb, a streamerz-obs test build; or Windows with a copy of OBS |
| `stream-cost.py` | What the Stream page costs beside a live OBS | Real graphics card, OBS |
| `test-lighter.py` | Overlay pages made into films and put back, and what OBS saves | OBS |
| `test-obs-module.py` | The OBS module inside a private OBS | Display, OBS |
| `test-obs-outputs.py` | Streaming outputs and their plugins, to receivers on this computer: horizontal, vertical, one refused, enhanced broadcasting, changed in OBS, and stop all, with and without the OBS module | Display, OBS, the plugins, for `multi-module` a streamerz-obs build |
| `check-overlay-obs.py` | One overlay page inside a private OBS, pixel by pixel; the website's tests use it | Display, OBS |
| `fake_obs.py` | A pretend OBS with its plugins, for the tests and by hand | |
| `ui-smoke.py` | Every page, narrow and wide, in any language | Display, a `dev-ui` build |
| `ui-shot.py`, `ui-chat.py` | Pictures of pages, and of a full chat | Display, a `dev-ui` build |
| `ui-spacing.py` | The empty space around the blocks of those pictures | |
| `theme-check.py` | The window follows the desktop's look (`fake-portal.py` is the pretend portal) | Xvfb, sway |
| `mcp_smoke.py` | Every MCP tool | Display, a `dev-ui` build |
| `pretend-agent.py` | A pretend agent for Ask AI, no provider | |
| `linux-input.py` | Key Press and Mouse Click on X11 | Display |
| `tiktok-setup.py` | The browser extension's setup, in a Chromium profile of its own | Display, Chromium |
| `test-sounds.mjs` | Sounds on this computer's real output | A dev instance |
| `test-overlays.mjs`, `test-examples.mjs`, `test-subathon-overlay.cjs` | Overlays, see above | Chromium |
| `styles.mjs`, `fonts.py`, `icons.sh` | Draw the generator's styles, the overlay fonts and the logos again | |
| `stream-check.mjs` | The Stream page against the platforms' own answers | A dev instance, logins |
| `scenario-todo.py`, `automation-audit.py` | What no scenario covers; what each type's form and reference have | |
| `sb.sh`, `sb-oracle.py`, `sb-probe.py` | The real Streamer.bot: start, run test actions, read what a trigger passes | Wine, Streamer.bot |
| `windows.sh` | Builds the exe on Linux and runs the scenarios, smoke, tests or `live` (`windows-live.py`) under Wine | cargo-xwin, Wine |
| `wine/build.sh` | A Wine that can show the window | clang |
| `windows-build.ps1` | Builds the exe on Windows as the CI does, with `-Test` and `-Scenarios` | Windows |
| `windows-cost.py`, `windows-stream.py` | What the window and the Stream page cost on Windows | Windows |
| `windows-crash.py`, `windows-crash.ps1` | Crash and come back on Windows; read a real crash from its log | Windows |
| `check-windows-icon.py`, `check-packages.sh` | The exe's icon; what the Linux packages hold | |
| `build-env.sh` | Settings for faster local builds | |
| `appimage.sh`, `packages.sh`, `publish-repos.sh`, `sign-release.sh`, `release-version.sh`, `release-reuse.sh` | Releases, run by the CI | |
| `package-extensions.py`, `publish-extensions.py`, `chrome-token.py` | The browser extensions for the stores | |

`harness.py` is what the scripts share, and `test_*.py` are the tests of the scripts themselves:
`python3 -P -m unittest discover -s dev -p 'test_*.py'`.

## Results of the open version

Commands and results of the version being worked on go here, with what couldn't be run said plainly. They go in its pull
request, and the next version starts this section again.

### 1.17.1 on Linux (i7-1355U, Iris Xe, Hyprland desktop)

| What | Result |
|---|---|
| `python3 -P dev/check.py`, everything merged | 20 steps passed: 2,003 and 303 tests, 21 ignored, lint, format, secrets, audit, locales, workflows, voice |
| `cargo xwin check`, the workspace with tests, and with `--features dev-ui` | Passed |
| `dev/ui-smoke.py`, and with `--locale pt_BR` | Passed. Both failed once while a Windows check and an OBS were running beside them, and passed alone |
| `dev/test-face-module.py` in a private OBS with the real add-on | Passed: looks, a timed one, actions on the face, on disk at once, back after OBS is killed, off leaves nothing |
| The same with `--try-on` | Passed, looked at |
| `dev/test-face-module.py` with the gallery in OBS | Passed: a design saved from Streamerz is listed, worn, and still there after OBS is killed. Found and fixed: the reply lost the design's id |
| The gallery in a private OBS 33.0.3, by hand, 300 to 1150 wide, English and Portuguese | Looked at: wear, take off, play, stop, import (JSON and GLB), remove, damaged files, hotkeys after a restart. Not run on Windows |
| streamerz-obs with the gallery: `ctest`, the Python tests, the release headers | 21 of 21, 11 of 11, built |
| `dev/face-page.py` in English and dark, Portuguese and light | Passed, looked at |
| `dev/test-examples.mjs`, a throwaway instance | Passed (the real Spotify song and a system voice aren't on this computer) |
| Examples panel with a new set, on X11 and a headless Sway | Looked at, the same |
| `dev/hidden.py`, against 1.17.0 built here | The same: 6.5 to 6.7 MB alone, 13.6 MB with OBS, 6.6 MB with Kick alone, 0.00% idle |
| `dev/busy.py`, against 1.17.0 built here | The same: a start in 7 ms, 17 to 199 us a message, the slowest 0.3 to 0.4 ms |
| `dev/crash.py` on the release build | Back with OBS within 0.3 s after each crash, stays closed after the fourth |
| streamerz-obs: `ctest`, the Python tests, the commit rule, the release build against the pinned headers | 20 of 20, 10 of 10, passed |
| streamerz-web: `npm run check` | 99 unit, 5 MCP, 45 browser and 3 account tests passed |
| Every page of the website's dev server, two sizes, both languages | 246 addresses each. Found and fixed: preview pages 404 in dev, search dead on two guides, three layout faults |
| Not run | Windows (the laptop didn't answer), a camera and a real person, `shellcheck`, Hyprland itself, release packaging, signing, live accounts, GitHub-only checks |
| Recording a shortcut: `cargo test` of the program, its crates and the window, and the patched GPUI's own layout test | 2,104, 306 and 1 passed |
| `dev/journeys.py run shortcuts` on Xvfb, headless Sway and a private Hyprland | Steps passed on all three. Opening the form took over 200 ms on Xvfb, drawn in software |
| Real key presses on Xvfb: shifted signs, keypad, media, Win, German and French layouts, AltGr, keys held down | Recorded, or refused with a reason. Shortcuts come back after finish, Esc, focus loss and the window's process killed |
| The same shortcut bound through the real portal in a private Hyprland | Unbound while recording, bound again after. A press from a virtual keyboard doesn't reach Hyprland's binds, so firing it wasn't seen |
| `Streamerz.exe` under the patched Wine | The same presses, F13 and the live shortcut passed. The German layout didn't load there |
| `dev/hidden.py`, against the build before it | The same: 5.4 MB alone, 10.7 and 10.8 MB with OBS, 0.00% idle |
| Recording a shortcut, not run | Real Windows, KDE and GNOME, a physical keyboard |

## Desktop journeys, 2026-12-26

Run `cargo build --profile fast --features dev-ui` and
`python3 -P dev/journeys.py run` on Linux. See [JOURNEYS.md](JOURNEYS.md) for review.
The first eight Xvfb walks used a fake OBS, offline build fixture and pretend chat.
The Clock example crashed before the single-page fix. After the fix the source reached
Live. The install confirmation no longer showed Installing before approval.
Six walks passed the automatic checks. Face installation and Clock missed the 200 ms
limit. Visual review also found missing guidance for absent OBS and a failed build,
and captures taken during the command editor transition. The runner now allows the
transition to settle after timing the response and skips clicking the selected Clock.
No real plugin, camera, accounts, public service or release package was tested here.

## Button grids and the shortcut row, 2026-12-28

Linux, hidden display. `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` (also with
`--features dev-ui`), `cargo test` (2,010 in the program, 308 in the window) and
`dev/ui-smoke.py` in `en_US` and `pt_BR` passed. The smoke now opens an action with a trigger and a
sub-action at three widths, and `overflow` reports a button too narrow for its words. With the old
column rule it failed with six cut buttons, and the new shortcut test failed with the label centred.
Windows, `dev/check.py`, `dev/crash.py` and the RSS and idle CPU comparison were not run.

## Help chips and Portuguese example texts, 2026-12-28

Linux, hidden display. `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`,
`cargo test --workspace` (2,018 in the program, 154 in the window), the window's
`cargo test --features test-support` (312) and `dev/ui-smoke.py` in `en_US` and `pt_BR` passed.
The smoke now opens a trigger's help at both widths in every language. Before the fix it failed in
`pt_BR` with a chip 1296 px wide cut at the dialog's edge, and the new chip test failed without the
wrap. The overlay generator's cards were looked at at 1100 and 540 px in `pt_BR`. The category and
tag chips of the Stream cards are covered by their test only, as they need an account.
The test counts are from the shared checkout, with unfinished shortcut work also in it.
Windows, `dev/check.py`, `dev/crash.py` and the RSS and idle CPU comparison were not run.

## Shortcuts on a Brazilian keyboard, 2026-12-28

| Check | Result |
| --- | --- |
| `dev/linux-input.py` on Xvfb, ABNT2 | Ç ; ' / ´ ] [ ~ \ and the keypad comma each fire from the key that prints them, and alone. The layout was changed while Streamerz listened |
| `dev/journeys.py run abnt2 shortcuts` | The same keys and Print Screen recorded under their own sign. The list found Ç by typing it. Found and fixed: Cancel did nothing after picking a key from the list |
| `Streamerz.exe` under a patched Wine 11.23 on an ABNT2 display | The nine keys and Print Screen recorded and fired. Wine gives three of them other codes than Windows, and sends a press for Print Screen, so neither is proof for Windows |
| `cargo test`: the program and its crates, the window | 2,113 and 312 passed. The shortcut tests also passed as a Windows program under Wine |
| The layout read from a real Hyprland session | Its own keys were listed. Firing there was not tried |
| Not run | Real Windows, KDE, GNOME, reading the keyboards on Wayland without the portal |

## TikTok sending comes back by itself, 2026-12-28

Linux, hidden display. `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`,
`cargo test --workspace`, the extension's 131 tests, `cargo xwin check -p streamerz --tests`,
the `tiktok-sending` and `command` journeys and `dev/ui-smoke.py` in `en_US` and `pt_BR` passed.
The first journey pictures showed the warning running out of its card, so it is shorter and wraps now.

The background start was tried with the bundled extension installed in scratch profiles of
Chromium 159 and Brave 1.101.68, against a stand-in for Streamerz's socket:

| Case | Chromium | Brave |
|---|---|---|
| Closed, `--no-startup-window` | connected in 0.3 s, no window, still connected later | the same |
| Closed, background apps turned off in the browser | starts and ends by itself, not connected: the streamer is told | connected, still there after 38 s |
| Already open with a window | goes to the open browser, no new window, focus unchanged | the same |
| Last window closed | stays connected | the same |
| Last window closed, background apps turned off | the browser ends and the link with it | the same |

Firefox headless holds the profile and keeps the normal window from opening, so it is only told about.
Not tested: the background start and the notification on real Windows, a real TikTok live,
`dev/check.py`, `dev/crash.py`, and the RSS and idle CPU comparison.

## OBS outputs: what is live, and stop all, 2026-12-28

Linux, a private OBS 33.0.3 on the hidden display, the real Aitum and Multi-RTMP plugins, and FFmpeg receivers on
127.0.0.1. No public service.

| Check | Result |
|---|---|
| `dev/test-obs-outputs.py`, all 13 cases | 12 passed. `multi-module` failed with the installed 1.17.0 module, which sends no output events, and passed three times with the new build |
| `multi-all` and `multi-module`: main, two horizontal, two vertical, one refused | All five shown live, the refused one not. Stop all closed every receiver, one set to be ignored too, and with the module one that was reconnecting |
| The same, changed in OBS itself | A stop shows 0.22 s after its receiver closed, a start by its first frames, a lost server in 0.25 to 0.28 s (with the module only) |
| `stock-multitrack`: enhanced broadcasting with two sizes | The main stream shows live, and stop all closed it |
| Connecting while OBS still loads | Requests refused with "not ready" are asked again, and the page fills in |
| Three private OBS at once, 35 s of starts, stops and about 22,000 reads of each kind, then closed idle and in the middle of stops | No crash, no hang, the slowest answer 0.07 s |
| `dev/journeys.py run outputs outputs-pt`, 1100 and 640 px, English and Portuguese | Passed, looked at |
| `dev/ui-smoke.py`, and with `--locale pt_BR` | Passed |
| `python3 -P dev/check.py --windows` | 20 of 21 steps passed. The unit tests failed once, as a guide was edited while they ran, and passed when run again |
| Not run | Windows itself, the crash that was reported (its OBS log is gone), release packaging, `dev/crash.py`, `dev/hidden.py`, public services |

## TikTok recovery and OBS outputs together, 2026-12-28

Linux, on the combined branch after both fixes and the reopen switch.

| Check | Result |
| --- | --- |
| `dev/check.py --windows`, with the Windows type check | 21 of 21 steps passed |
| `dev/ui-smoke.py` in `en_US` and `pt_BR` | Passed |
| `dev/journeys.py run tiktok-sending outputs outputs-pt` | Passed; the pictures were looked at |
| `dev/journeys.py run shortcuts command` | `shortcuts` passed. `command` passed its steps, with two marginal slow ones while the load was 4 to 8 |
| `dev/crash.py` on the release build | Back and connected to OBS in 0.3 s; stays closed after the fourth crash and after quit |
| `dev/hidden.py`, 1.17.0 then 1.17.1, run twice with the order swapped | 1.17.0: 6.6 to 6.8 MB alone, 13.1 to 13.7 MB with OBS. 1.17.1: 6.4 to 6.6 MB alone, 12.9 to 13.5 MB with OBS. Idle CPU 0.00% in every run |

## Windows pass for TikTok recovery, OBS outputs and shortcuts, 2026-12-28

On a real Windows 11 laptop with a Brazilian keyboard, at 8a313f06 (module 9c7684e, extension e9dbd92).

| Check | Result |
| --- | --- |
| fmt, clippy, fast and release builds | Passed |
| `cargo test --workspace`, window tests | Passed. `scenario::tests::scenarios` (files) failed once in eight runs, unchanged by this version |
| `dev/ui-smoke.py` (both languages), `dev/windows-crash.py` | Passed |
| Hidden with OBS, release | 4.4 MB of its own, 0.00% CPU (1.17.0: 4.3 MB) |
| Shortcuts, real presses | The Brazilian punctuation keys, keypad `,` and `.` and Keyboard Press work. Print Screen with Ctrl or Alt fires; alone, Windows opens screen capture instead (the form now says so) |
| TikTok sending, Brave with a scratch profile | Started in the background and linked in under 1 s with no window and unmoved focus; the switch turns it off; the warning reaches the notification center. Not tried: a real live |
| OBS 32.1.2 and portable 33.0.3, with and without the module | Outputs shown and all stopped, local receivers only |
| Portable OBS | It does not read `%ProgramData%`, where Streamerz installs the module |
| Not run | A module install into `%ProgramData%` for a normal OBS 33 |

The pass found two shortcut problems, fixed and checked again the same day:

| Check | Result |
| --- | --- |
| Windows: tests, clippy, fmt | Passed, 2,236 and 311 window tests |
| Windows: Print Screen note, both languages, narrow and wide | Shows for Print Screen alone, gone with Ctrl or Alt, nothing cut off |
| Windows: searching "1" and "/" | "1" first. "/" still lost to Play/Pause on the Brazilian keyboard; fixed by putting single signs first (checked there with replayed key messages) |
| Linux: `cargo fmt --check`, clippy, `cargo test --workspace` | Passed, 2,280 tests |
| Linux: `dev/journeys.py run abnt2` | "/" is offered first and saved as Ctrl+Shift+/ |

## Chat link previews, 2026-12-28

- Linux, private settings, `env -u WAYLAND_DISPLAY DISPLAY=:99`. Built with
  `cargo build --profile fast --features dev-ui -j 6`. Ran the `chat-links` and `chat-links-pt`
  journeys with the private window's own input and screenshots on that display. Both passed.
  Reviewed 1152x820 and 640x720. The full cards stayed 62 px high. The user card showed the same
  artwork. The lookalike had no card. The context menu offered Open and Copy. Turning off Spotify
  left its address in place. Memory saver disabled the master switch.
- Live public requests returned titles and artwork for YouTube, Spotify, SoundCloud and Kick.
  Spotify omitted the artist. TikTok returned a player without a title or picture. Both Twitch
  Helix calls returned 401 without a login. Tested successful Helix shapes with fixtures only.
- `python3 -P dev/locale.py check`, `python3 -P dev/scan_secrets.py` and `cargo fmt --check` passed.
- `cargo test -j 6 --workspace -- core::links:: core::chat:: core::images:: core::sections:: core::boundary:: http::tests:: mcp::tests::link_preview_settings_reach_chat controls::chat::tests::preview_artwork controls::markdown::`
  passed, 94 core tests and four frontend tests.
- `cargo clippy --workspace --all-targets -j 6 -- -D warnings` passed.

## Floating chat styled in its window, badges, placeholders, 2026-12-28

Linux (i7-1355U), private settings, `env -u WAYLAND_DISPLAY DISPLAY=:99`.

| What | Result |
|---|---|
| `python3 -P dev/check.py --windows --release` | 27 of 28 steps passed: 2,044 tests of the program, 57, 28, 9 and 10 of its crates, 156 of the window, lint, format, secrets with the history, audit, locales, workflows, voice, `cargo xwin check`, scenarios, release build, AppImage and packages |
| `dev/check-packages.sh` | Couldn't run: `dpkg-deb` and `rpm` aren't on this computer. The same files were found in the .deb and .rpm with `bsdtar`, in the Arch package with `tar`, and `flatpak repo` read the repository |
| `dev/floating-test.py` | Passed on x11, composite, wayland and scaled. It now pulls the edge of the names' column fast, and expects one change told |
| `dev/ui-smoke.py`, and with `--locale pt_BR` | Passed, 12.7 MB and 0.00% idle. It failed once on a count of sections that was out of date |
| Journeys `styling`, `styling-pt`, `windows`, `windows-kinds`, `windows-recovery`, `chat-links`, `chat-links-pt` | Passed and looked at. Beside the smoke, some first changes took over 200 ms; alone, none did |
| Real chats of a Kick and a TikTok live, read only, beside their own pages | Looked at: badges, labels, emotes, held places, every look, small alerts, the chat overlay |
| The floating window alone, against the build before it | 8.5 MB before, 8.6 to 8.8 MB after, 2.6 MB its own in both. With the list of fonts open 15.0 MB, locked again 10.4 MB. 0.00% idle |
| `dev/hidden.py` on the release build, three times | 6.5 to 6.7 MB alone, 13.5 to 13.8 MB with OBS, 6.6 and 6.7 MB with Kick alone, 0.00% idle: the same as 1.17.0 |
| `dev/busy.py` on the release build | A start in 5 ms, 16 to 176 us a message, the slowest 0.4 to 0.5 ms |
| `dev/crash.py` on the release build | Back with OBS within 0.9 s after each crash, stays closed after the fourth |
| The floating window's Windows build under Wine, in a prefix of its own | The tools, pulling the column's edge and the retro windows look the same as on Linux, picture by picture |
| Not run | Windows itself: the laptop didn't answer. `dev/windows-floating.py` has a step for the styling, never run yet. TikTok's smileys in the picker were checked by request and tests, not sent to a live. Signing and GitHub-only checks |

## Styling tools that fill the window, waiting by MCP, AI services, 2026-12-29

Linux (i7-1355U), private settings, `env -u WAYLAND_DISPLAY DISPLAY=:99`. The AI service was a pretend one on this
computer with a made-up key: no real provider was asked and nothing was sent to a real chat.

| What | Result |
|---|---|
| `STREAMERZ_VERSION=v1.17.1 python3 -P dev/check.py --windows --release` | 27 of 28 steps passed: 2,494 tests, lint, format, secrets with the history, audit, locales, workflows, voice, `cargo xwin check`, scenarios, release build, AppImage and packages |
| `dev/check-packages.sh` | Couldn't run: `dpkg-deb` and `rpm` aren't on this computer. The files of the .deb, .rpm and Arch package were listed with `bsdtar` and `tar` |
| `dev/check.py --fast`, after the last changes | All 15 steps passed |
| Three Stream page tests failed at random beside others | A window closed by another test ended theirs. They hold the tests' lock now: four runs in a row passed |
| Journeys `ai`, `ai-pt`: add a service, its small model picked, test it, install AI answers chat, its settings, one question asked for three messages and answered as a reply | Passed and looked at, also 620 and 900 wide. Found and fixed: installing a template never opened its settings, labels cut off, the AI had to be typed by name, nothing said that an AI was missing |
| 16 journeys, two at a time | 12 passed. Four had a first change at 200 to 203 ms or none in time; alone, all passed |
| `dev/ui-smoke.py`, and with `--locale pt_BR`; the Templates page again after its last change | Passed, 12.7 MB and 0.00% idle |
| `dev/mcp_smoke.py` | Passed, 135 tools |
| `dev/floating-test.py` | Passed on x11, composite, wayland and scaled |
| `dev/hidden.py` on release builds, the day before and now | The same: 6.5 MB alone, 13.5 MB with OBS, 0.00% idle |
| `dev/busy.py` on the same builds | The same: a start in 7 ms, 16 to 186 us a message, the slowest 0.4 ms |
| `dev/crash.py` on the release build | Back with OBS after each crash, stays closed after the fourth and after quit |
| The floating window's Windows build under Wine, in a prefix of its own | The tools at 400 to 760 wide, pulling the column's edge and the retro windows, looked at |
| Not run | Windows itself: the laptop didn't answer. A real AI provider, a real Ollama or LM Studio, and an answer sent to a live chat. Signing and GitHub-only checks |
| The moving emote's test, after it failed once on the Windows of the CI | It counted pictures in 400 ms, which a busy computer misses. It now waits for seven moves and fails only when they come too fast or never: 120 of 120 passed here under full load |

## Chat messages that fail: TikTok's page, Kick's refusals, the log, 2026-12-29

Linux (i7-1355U), private settings, `env -u WAYLAND_DISPLAY DISPLAY=:99`. The browser, TikTok's answers and Kick's were
pretend ones: nothing was sent to a real chat.

| What | Result |
|---|---|
| The extension as it was, with five messages answered by an empty 200, a page of HTML or a failed request | It kept the same dead page every time. Only a 30 second timeout replaced it |
| `npm run check` in streamerz-extension | Passed, 133 tests |
| `python3 -P dev/check.py --fast --windows` | All 16 steps passed, `cargo xwin check` included |
| `dev/scan_secrets.py --history`, `cargo audit`, `target/release/Streamerz --scenario tests/scenarios` | Passed, 197 of 197 scenarios |
| Release build, `dev/appimage.sh`, `dev/packages.sh` | Built. `dev/check-packages.sh` wasn't run: `dpkg-deb` and `rpm` aren't on this computer |
| Journeys `tiktok-refusing`, `tiktok-refusing-pt` (new, 1152 and 640 wide) and `tiktok-sending` | Passed and looked at |
| Journeys `command`, `ai`, `chat-links` | Passed alone. Beside a release build some first changes took over 200 ms |
| `dev/ui-smoke.py`, and with `--locale pt_BR` | Passed, 12.7 MB and 0.00% idle |
| `dev/hidden.py`, 1.17.1 and now | 6.8 and 6.7 MB alone, 13.8 and 13.5 MB with OBS, 0.00% idle in both |
| `dev/busy.py`, 1.17.1 and now | The same: 22 to 24 us a message, the slowest 0.8 to 1.0 ms. Compare builds from the same disk: one in `/tmp` looked 3 ms faster on its slowest message |
| `dev/crash.py` on the release build | Back with OBS within 0.4 s after each crash, stays closed after the fourth and after quit |
| `dev/windows.sh scenarios` (Wine) | 197 of 197 |
| `dev/windows.sh tests` (Wine) | It ended in a stack overflow, since only cargo gave the tests their stack: the script does now. 2,039 passed and three failed. One passes alone. A folder watched again and an open module replaced fail alone too, in code this version doesn't change: they passed on the Windows of 1.17.1's CI |
| Not run | Windows itself: the laptop didn't answer. A real TikTok live, a real Kick chat, and what made TikTok stop answering: the log didn't say, and now it does. Signing and GitHub-only checks |

## The log, its page and Windows shortcuts, 2026-12-30

Linux (i7-1355U) with private settings, `env -u WAYLAND_DISPLAY DISPLAY=:99`, and a real Windows 11 laptop with a Brazilian
keyboard.

| What | Result |
|---|---|
| `python3 -P dev/check.py --fast --windows` | All 16 steps passed. The log, crash and scenario tests ran again after the last two fixes |
| Release build: `--scenario tests/scenarios`, `dev/crash.py` | 197 of 197. Back with OBS within 0.3 s after each crash, stays closed after the fourth and after quit |
| `dev/windows.sh scenarios` (Wine) | 197 of 197 |
| `dev/ui-smoke.py`, and with `--locale pt_BR` | Passed, 12.7 MB and 0.00% idle |
| `dev/hidden.py`, 1.17.1 and now | 6.5 and 6.1 MB alone, 13.5 and 13.2 MB with OBS, 0.00% idle in both |
| `dev/busy.py`, 1.17.1 and now | 23 and 21 us a message, 210 and 207 with actions. The start had become 5 ms slower, by putting the last run's log away: that waits 3 seconds now, and it takes 19.8 ms against 19.7 |
| Journeys `log`, `log-pt` (new, 1152 and 640 wide) | Passed and looked at |
| Windows: real keys, `dev/windows-shortcuts.py`, 1.17.1 | 10 of 17 checks failed, with nothing run or the wrong shortcut: one another program holds, F12, the keypad with Num Lock off or Shift, its Enter, Ctrl+Pause, and any over a game that turns shortcuts off |
| Windows: the same, now | All 17 passed, twice in a row, and Print Screen too (Windows opens its screen capture as well) |
| Journeys: 21 others that the log or the forms could touch | Passed, but `windows-kinds`: its "Add" took 202 to 222 ms where 200 are allowed. Repeated alone, five times each, it takes 171 ms before this version and 172 now |
| Windows: `cargo test --workspace`, window tests, scenarios | 2,316, 315 and 197, all passed |
| Windows: `dev/windows-crash.py` on a release build | Back in 0.5 to 1 s, with OBS in 1.4 to 1.9 s, stays closed after the fourth. 4.5 MB of its own hidden with OBS, 0.00% idle |
| Windows: `dev/ui-smoke.py`, both languages | Passed |
| Windows: the Log page, both languages, wide and at 640 | Right, and Save to send opens its folder. Found and fixed: a user name written with `/`, in lower case or inside JSON wasn't hidden, the search was too narrow at 640, and the start didn't say which Windows it is |
| Not run | A real game, above all one run as administrator. A person's own keyboard: the keys were sent by the test. Signing, the .deb and .rpm checks and what only GitHub does |

## Chat notices and diagnostics, 2026-12-30

- The Chat test listens for live lines and alerts and reads both kinds of history after a failed Kick
  send and an unconfirmed TikTok send. Chat shows both notices, the log keeps the details and the
  viewer feeds get neither.
- In the extension, `EXTENSION_VERSION=1.7.3 npm run check` passed all 134 tests, including two page
  failures, reuse of a saved answer, a reconnect to an older desktop and filtering unexpected headers.
  `python3 -P dev/sync-extension.py` and `python3 -P dev/verify-contracts.py` passed.
- In the OBS module, `cmake -S . -B build`, `cmake --build build --target streamerz-obs -j 4`,
  `ctest --test-dir build -R '^(profiler|links|view|outputs|film)$' --output-on-failure` under Xvfb
  and `python3 -P -m unittest discover -s tests` passed (5 libobs and 11 script tests).
- `env -u WAYLAND_DISPLAY xvfb-run -n 99 python3 -P dev/test-obs-module.py ../streamerz-obs/build/streamerz-obs.so`
  passed for stock OBS, sound levels and Aitum Vertical. Fixed the test's setup to use the private
  plugin folder the fixture makes. Each OBS log identified the build that answered.
- With `cargo build --profile fast --features dev-ui` on display 99, a private Chromium profile with
  the bundled extension reported the missing TikTok login in the app's disk log without the pairing
  token. A private OBS answered version and outputs, then refused a view of a missing scene. The app
  logged the request, result and time, folded duplicate reads and left out the scene name.
- `python3 -P dev/check.py --fast --windows` passed 15 steps including the Windows type check and
  317 frontend tests. The remaining step, `cargo test --profile ci-test --workspace --exclude streamerz-frontend --locked`,
  passed on rerun (2,207 passed, 23 ignored). The first run had the earlier copy of the Chat guide
  built in and a local donation socket took 3.25 s during linking, longer than the test's 300 ms.
  `cargo clippy --all-targets -- -D warnings` passed after keeping the filter for known browser codes
  explicit. `target/fast/Streamerz --scenario tests/scenarios` passed all 197.
- No live chat posts, native Windows run of these diagnostics, signing, store, release packaging or
  GitHub-only checks in this pass.

## Release checks for 1.17.2, 2026-12-30

- `python3 -P dev/check.py --windows` passed all 21 steps on Linux, including 2,207 core and
  workspace tests (23 ignored), 317 frontend tests, Voice, Clippy, locale and workflow checks,
  extension packaging, the history scan and the MSVC cross-check. The first audit reported
  RUSTSEC-2026-0741. After `cargo update -p zvariant --precise 5.15.2` the audit passed with
  13 allowed warnings. `cargo fmt --check` and `cargo clippy --all-targets -- -D warnings` passed.
- `STREAMERZ_VERSION=v1.17.2 cargo build --release --locked` and
  `cargo build --release --locked --manifest-path voice/Cargo.toml` passed.
  `target/release/Streamerz --scenario tests/scenarios` passed all 197.
  `sh dev/appimage.sh v1.17.2`, `dev/packages.sh v1.17.2` and `bash dev/check-packages.sh`
  passed for the standalone program, AppImage and zsync file, deb, rpm, Arch and Flatpak repository.
  Both `dpkg-deb` and `rpm` read version 1.17.2.
- After `cargo build --profile fast --features dev-ui`, `python3 -P dev/ui-smoke.py` passed in
  English and with `--locale pt_BR` on display 99. `python3 -P dev/crash.py target/release/Streamerz`
  reconnected to the OBS fixture in 0.3 to 0.4 s, kept three reports and stayed closed after
  a fourth crash and after quit.
- `python3 -P dev/hidden.py` compared the published 1.17.1 and this build in private profiles.
  Hidden RSS went from 6.3 to 6.2 MB alone, from 13.1 to 13.2 MB with the OBS fixture and
  stayed at 6.2 MB with Kick only. Idle CPU was 0.00% in every case.
- In both component repositories, `scripts/commits.sh origin/main..HEAD`, `git diff --check origin/main`
  and `actionlint` passed. The extension checks above passed again for 1.7.3.
  In the OBS repository, `shellcheck scripts/*.sh .githooks/*`, the 11 script tests and
  `cmake --build build --parallel 3` passed. Under Xvfb with software rendering,
  `ctest --test-dir build --output-on-failure --timeout 300` passed 21 of 22.
  The timing check in `face clip set` failed intermittently during compilation. Once the builds
  finished, `ctest --test-dir build -R '^face clip set$' --repeat until-fail:3` passed three
  times in a row without changing the test or its limits.
- No live chat posts or combined live Twitch and OBS measurement. Native Windows execution of the
  final changes, packaging the OBS DLL with the Linux module, signing, store submissions and
  GitHub artifact reuse were outside these local checks.

### Floating chat on Windows

The Windows job on 0059a6da counted three frames while fading a line. The test slept between
frames and could miss a 45 ms step. It now advances both clocks to just past each requested
redraw and stops at expiry. It checks all seven opacity levels, that the line clears at one
second and that an empty window schedules nothing. The app still uses the system clocks.

- `cargo test --profile ci-test --locked -p streamerz-floating --lib` passed 29 tests on Linux.
- `cargo xwin test --profile fast --locked --no-run -p streamerz-floating --lib --target x86_64-pc-windows-msvc --target-dir target/xwin`
  built the Windows tests. In a private Wine prefix the fade test passed five consecutive
  runs, then all 28 active tests passed with four test threads. Native Windows runs in CI.
- `python3 -P dev/check.py --windows` passed all 21 steps again, including 2,207 workspace
  and 317 frontend tests. `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`,
  `python3 -P dev/sync-extension.py` and `python3 -P dev/verify-contracts.py` passed.
- Repeated the 1.17.2 release build and Linux packaging commands above. All 197 scenarios
  passed on the rebuilt binary and `bash dev/check-packages.sh` passed.

## Shared chat pictures, the moderation bridge removed, 2026-12-30

- `python3 -P dev/check.py --windows` passed all 21 steps on the final code: formatting, Clippy, the
  workspace, window and Voice tests, the Windows type check, scripts, locales, secrets, `cargo audit` and workflows.
- `cargo test --profile ci-test --locked -p streamerz-floating --lib -- --include-ignored` passed 31 tests.
  With `SHOW` set it drew a shared chat line in all ten looks, checked by eye.
- `python3 -P dev/ui-chat.py` at 640, 1100 and 1500 wide, dark and light, together and side by side: a real
  Twitch channel's picture was found by its id and drawn with the logo, an unknown channel got the icon.
- `python3 -P dev/floating-app.py` passed. A copy of it with the network on showed the picture arriving in the
  floating chat after its line.
- `python3 -P dev/ui-smoke.py` passed in English and with `--locale pt_BR`, side by side on two displays.
- `STREAMERZ_VERSION=v1.17.3 cargo build --release --locked`, then `--scenario tests/scenarios` passed all
  197 and `python3 -P dev/crash.py target/release/Streamerz` passed.
- `python3 -P dev/hidden.py`, 1.17.2 against this build: 6.2 and 6.4 MB alone, 13.2 and 13.3 MB with OBS, 6.4 and
  6.4 MB with Kick only. Idle CPU was 0.00% in every case.
- TikTok extension 1.7.4: `npm run check` passed 118 tests. The store zip, loaded without its key in
  Chromium 159, had TikTok ready in 0.7 s, where 1.7.3 gave up after 30 s. Signed out only.
- `sh dev/appimage.sh v1.17.3`, `dev/packages.sh v1.17.3` and `bash dev/check-packages.sh` passed.
- The floating chat's Windows tests, built with `cargo xwin test -p streamerz-floating --lib`, passed 31 of 31 in a
  private Wine prefix.
- Not done: a real Windows computer (the test laptop was offline), signing, sending on TikTok signed in, Edge,
  Firefox and a real shared chat.

## A floating chat that keeps closing, 2026-12-30

A 1.17.2 log from Windows 11 only said "Floating chat closed" over and over. What ended the window was thrown away, so
the cause on that computer isn't known. Run again on this code: `check.py --windows`, both `ui-smoke.py` runs, the
release build, the scenarios, `crash.py`, `hidden.py` and the packages. Not run again, as nothing in them changed:
`ui-chat.py` and the extension's checks.

- Tried and not the cause: the released 1.17.2 `Streamerz.exe` opened in a private Wine prefix locked, unlocked, being
  moved, out of captures and centered, on 1920x1080, 1366x768 and 1024x600 in 16 bits, with the texts in pt_BR. The
  Linux 1.17.2 opened under `qemu-x86_64-static` as a Core 2 Duo, Nehalem, Sandy Bridge and Opteron G3.
- `python3 -P dev/floating-app.py` ends the window at a picture, with a panic and without a word: it comes back without
  that picture after 1 and 2 tries, and the log says why. The dev Windows build did the same under Wine.
- A Windows build that is refused its first three pictures stays open and draws. Refused every time, it ends after 15
  seconds with the reason (`refused` in `dev/windows-floating.py`, only that part run, under Wine).
- `python3 -P dev/floating-test.py` passed on X11, a compositor, Wayland and scaled. The Windows tests of the floating
  chat passed 31 of 31 under Wine.
- Not done: a real Windows computer, and the computer it happened on.

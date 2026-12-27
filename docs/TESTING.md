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
| `test-obs-outputs.py` | Streaming outputs and their plugins, to receivers on this computer | Display, OBS, the plugins |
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

### 1.17.0, the clean up (833085ca)

| What | Result |
|---|---|
| `python3 -P dev/check.py --windows` | 21 steps passed: format, lint, secrets, audit, locales, workflows, scripts, voice, Windows type check |
| Rust workspace, window | 2,009 and 303 passed, 21 ignored (they need a real service) |
| `dev/ui-smoke.py`, and with `--locale pt_BR` | Passed |
| `dev/hidden.py`, `dev/busy.py` against 1.16.0 | In PERFORMANCE.md |
| `dev/crash.py` on the release build | Back with OBS within 0.4 s after each crash, stays closed after the fourth |
| Windows 11 laptop: unit tests, scenarios, `dev/ui-smoke.py` in both languages | Passed, 194 of 194 scenarios |
| Windows 11 laptop: `dev/windows-crash.py`, `dev/windows-stream.py`, `dev/windows-cost.py` | Back in 0.4 s; the Stream page costs the same |

### 1.17.0, the floating chat

| What | Result |
|---|---|
| `python3 -P dev/check.py --windows` | 21 steps passed. The texts and errors changed after it were checked again by lint and their own tests |
| `dev/floating-test.py` on X11 without and with a compositor, Wayland, Wayland at 150% | Passed |
| `dev/floating-app.py`, and with `--locale pt_BR` | Passed |
| `dev/ui-smoke.py`, and with `--locale pt_BR` | Passed |
| `python3 -P dev/check.py --windows --fast`, `dev/crash.py`, `dev/hidden.py`, `dev/busy.py`, with floating windows and face filters in | 16 steps passed, back within 0.3 s after each crash, the same memory and times as before them |
| `dev/journeys.py run command windows windows-kinds overlay face`, with nothing else running | Passed, first response under 200 ms, pictures judged |
| `dev/floating-web.py` on Hyprland, Sway and X11 | Passed: clicks, typing, wheel, and a page that keeps its place when locked |
| 195 scenarios on the release build | Passed |
| `dev/hidden.py`, floating chat off, against the build without it | 6.4 and 6.6 MB alone, 13.1 and 13.0 MB with OBS, 0.00% idle. The program is 1.0 MB larger |
| The Windows program under Wine | Draws, drags, and says when captures can't be kept out. Wine is not Windows |
| Windows 11 laptop (AMD graphics, 125%): `dev/windows-floating.py`, three times | Passed, and kept out of captures |
| Windows 11 laptop: web pages with WebView2 (clicks, keys, wheel, locked, see-through) and drags | Passed. The window trails the mouse by at most 6 points, a still one costs 0.00% |
| Not run yet | Two scales or graphics cards, sleep, GNOME, KDE, a real game, live accounts |

## Floating chat

Use an offline profile. The Linux scripts create private displays and temporary home folders.
They never send input to the current desktop. Build with `cargo build --profile fast --features dev-ui`.

- `cargo test --workspace --features dev-ui floating` covers starting off, settings, actions,
  filters, bounded rows, deletion, expiry, screenshots and placement.
- `cargo test -p streamerz-floating` covers how lines are laid out and drawn: right-to-left words, emoji,
  long names, moving emotes, what is drawn again, fades, removals, dragging.
- `python3 -P dev/floating-test.py` (10 seconds) runs the real window on four private displays at once: X11
  without a compositor, X11 with one, Wayland, and Wayland at 150%. It reads pixels, uses a mouse
  and counts frames: see-through, clicks, focus, fades, no window when quiet, floods, a moving
  emote, locking, dragging, another window on top, a compositor that stops, a screen that goes away. With
  `--out FOLDER` it saves each look locked and unlocked over three backgrounds. `--only wayland` runs one.
  For quick work on the window use `--bin target/fast/examples/floating` after `cargo build --profile fast
  -p streamerz-floating --example floating --features streamerz-floating/test-support` (seconds, not minutes).
  Needs Python with Pillow, GTK 4, PyGObject and Cairo, xdotool, Xvfb, Sway,
  grim, a C compiler, wayland-scanner and headers for Wayland, X11, XComposite, XFixes and XRender.
  The virtual pointer uses the protocol XML from Cargo's wayland-protocols-wlr sources.
- `python3 -P dev/floating-app.py` and `python3 -P dev/floating-app.py --locale pt_BR` exercise
  the running app, without the network. It starts with no child, checks filters, a transparent picture, the
  lock shortcut, moving, and that killing only the window brings it back with its lines. It saves
  `beside-LOCALE.png`, the same lines on the Chat page and in the floating chat, and the settings at both
  widths. Then it hides the main window, sends more chat and closes the floating chat by its own button.
- `python3 -P dev/floating.py` measures both renderers. See [Performance](PERFORMANCE.md#floating-chat).
- `python3 -P dev/floating-motion.py` (17 seconds) drags and pulls the window with a virtual hand in a hidden Hyprland
  at 125%, films every frame, and fails when it trails the pointer more than a native window does.
- `python3 -P dev/floating-web.py` (a minute) uses a web page by hand on hidden Hyprland, Sway and X11 desktops:
  see-through, a click, typing, the wheel, clicks that pass while locked, and no processor time once it is still. Then
  pages made as the chats of Twitch, YouTube and Kick are (`dev/floating_pages.py`), one with sound and video, and the
  preview that keeps clear of the form. `--only chats` or `--only run` does half.
  `--costs` measures a still and a moving page. Needs WebKitGTK 4.1 and wtype.
- The scenario runner includes `tests/scenarios/floating-chat.json`. It needs no display.

### Windows check

`dev/windows-floating-bundle.sh` builds both test programs here and makes `target/windows-floating`, a folder with everything the
check needs. Take it to Windows 10 version 2004 or later with Python 3.10 or newer and WebView2. On a clear main screen, run in it:

    python -X utf8 windows-floating.py floating.exe --app Streamerz.exe --out pictures

Leave the mouse and keyboard alone until it says Done, in about three minutes. It opens a white window, clicks only on that and
on the window under test, and says each step that passed: see-through, focus, clicks, fades, floods, a moving emote,
locking, dragging, coming back above a topmost game, and whether this Windows keeps the chat out of captures. Then a web
page: see-through, dark, a click, typing, the wheel, locked, and its processes ending with it. Then pages made as the chats
of Twitch, YouTube and Kick are, one with sound, and the preview that keeps clear of the form. It says how many points each
window trails the mouse, next to the best any window can do, and what each costs. At last Streamerz itself, with settings in
a temporary folder and without the mouse: a window called Chat, a second one, a wrong address and every other mistake, the
form with its preview, and recovery after an offline start. PowerShell stops the test page's renderer and browser
in turn and checks that the app reloads the page each time. Finally, Quit with that page still open. `--only chat`, `web`, `chats` or `app` does one part. `pictures/result.txt` has all it said.

For the hardware check use a disposable profile. Set the two displays to different scales
(for example 100% and 150%), with one attached to each GPU if available. Choose each display
in Chat, drag and resize, center, and click behind locked chat. Check that the game keeps its
keyboard focus and that Alt+Tab and the taskbar omit chat. Turn on Hide from captures and
check an actual screen capture. Turn it off and check the chat returns in the recording.
Disconnect the selected display, reconnect, change resolution and sleep past a message's
lifetime. Verify that chat remains reachable and old messages go away. Close the main
window to the tray and use the shortcut and tray controls. Check that hiding floating chat
removes its child process.

### 1.17.0, four more overlay looks (Front Page, Departures, Porthole, Curtain Call)

| What | Result |
|---|---|
| `cargo test --bin Streamerz examples::` | 5 of 5 passed: each one installs and passes the share checks |
| `node --test dev/overlays-client.test.mjs dev/overlays-examples.test.mjs` | 102 passed |
| `node dev/test-examples.mjs`, both parts, each with an instance of its own | Passed. It found names off the frame and a board with no words for the test: both corrected |
| Every page wide and tall, long names, Portuguese, alerts of each kind | Pictures judged |

### 1.17.0 with everything merged (b3945bf6)

| What | Result |
|---|---|
| `python3 -P dev/check.py --windows` | 20 of 21 steps passed: 2383 tests, 21 ignored. The contracts check still asked the website for the generator it no longer has: corrected, and its 91 tests pass |
| `dev/verify-contracts.py` with the website, extension, relay and OBS add-ons beside it | 5 of 5 passed |
| `dev/ui-smoke.py`, and with `--locale pt_BR` | Passed, one at a time (both use the same port) |
| `dev/journeys.py --jobs 1 run`, with the real face add-on | 14 of 14 passed |
| `dev/mcp_smoke.py`, `dev/face-page.py` | 133 tools passed; passed |
| `dev/hidden.py` (release build) | 6.6 MB alone, 13.6 MB with OBS, 6.7 MB with Kick only, 0.00% idle |
| `dev/crash.py` (release build) | Back with OBS within 0.4 s, stays closed after the fourth |
| Not run yet | `--release` packaging, the editor on Windows, live accounts, signing, GitHub-only checks |

### 1.17.0 with the four looks, the camera and the floating windows in (23265655 and after)

| What | Result |
|---|---|
| `python3 -P dev/check.py --windows` | 21 of 21 steps passed |
| `dev/ui-smoke.py`, and with `--locale pt_BR`; `dev/mcp_smoke.py` | Passed, 12.6 MB and 0.00% idle; 133 tools. The pages were looked at |
| `dev/crash.py`, `dev/hidden.py` and the scenarios, on the release build | Back with OBS within 0.3 s; 6.4 MB alone, 13.5 with OBS, 6.5 with Kick only, 0.00% idle; 196 of 196 |
| `dev/journeys.py --jobs 1 run`, all 16 walks | Passed and looked at. The ones that install the add-on ran under `bwrap --dev-bind / / --unshare-pid --proc /proc`, where the OBS in use can't be seen |
| `dev/face-page.py --no-install` in English, and in Portuguese with the light theme | Passed, looked at |
| `dev/looks.py` | Passed. Looking at it: Front Page's chat was black ink with no paper of its own, corrected |
| Floating windows in the way of a form | Seen in `windows-kinds`: a window made before covered the form of the next one. Unlocked ones now step aside until it closes. `windows` and `windows-kinds` again on X11 with a compositor, Sway and Hyprland: right in the pictures, slowest answers 204 to 243 ms |

### Floating windows: names, mistakes, see-through chats (1.17.0), on Linux with an i7-1355U and Iris Xe

| What | Result |
|---|---|
| `cargo test --workspace`, clippy, `cargo fmt --check`, `dev/locale.py check`, the script checks of `dev/check.py` | Passed: 2390 tests, 21 ignored |
| `target/release/Streamerz --scenario tests/scenarios` | 196 of 196 passed |
| `cargo xwin check --workspace --tests` | Passed |
| `dev/floating-web.py` on Hyprland at 125%, Sway, Sway at 150%, X11 with and without a compositor | Passed. A still page costs 0 to 0.4% |
| Public pop-out chats of Twitch, YouTube and Kick, signed out, judged by eye | See-through, readable on light and dark, and only the messages when locked. They stay so as the page changes |
| `dev/journeys.py run windows` on the five desktops | Passed. On a quiet computer at most one answer in a walk takes over 200 ms (213 to 227), as before |
| `dev/journeys.py run windows-kinds` and `windows-recovery` on X11, Sway and Hyprland | Passed, with more slow answers while something was compiling. Each desktop has a D-Bus of its own: no page complains about it. A computer without GStreamer's plugins gets one line saying what to install |
| `dev/ui-smoke.py`, with `--locale pt_BR`, and `dev/mcp_smoke.py` | Passed, 133 tools |
| `dev/windows-floating-app.py`, 6 runs, three at a time | Passed |
| `Streamerz.exe` under stock Wine, over its WebSocket | Chat, then Chat 2, and 13 mistakes that say the field and what to do. Stock Wine can't draw the window |
| `dev/hidden.py` (release build) before and after | 6.4 and 6.4 MB alone, 13.3 and 13.5 with OBS, 6.4 and 6.6 with Kick only, 0.00% idle |
| `dev/crash.py` (release build) | Back with OBS within 0.5 s, stays closed after the fourth |
| Not run yet | The Windows check with these pages, the Flatpak, chats while signed in, text inside a page's own frames. Dragging with a tablet or a virtual machine's pointer on Hyprland doesn't move a window |

### Face filters (1.17.0), on Linux with an i7-1355U and Iris Xe unless it says so

| Command | Result |
|---|---|
| `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace --locked` | clean; 2175 passed, 21 ignored |
| `cargo xwin check --features dev-ui` | clean |
| `ui-smoke.py`, and with `--locale pt_BR` | passed |
| `face-page.py`: English, Portuguese, light theme | passed |
| `mcp_smoke.py` | 132 tools passed |
| `test-face-module.py` | passed: a face found, a smile, a face lost, one for 2 seconds, OBS killed and back, off again with no thread left |
| `hidden.py` (release build) | 6.7 MB alone, 13.7 MB with OBS, 0.00% idle |
| `crash.py` (release build) | passed |
| `ctest -R "face\|tracking\|inference"` in streamerz-obs | 9 of 9 passed |
| Windows 11 laptop, Direct3D 11: every look, on and off, failing, memory, cost | passed, after a fix: what was in front of the face was hidden there. Drawn as on Linux (3 pixels differ) |
| Models on the card against the processor's, `face-test card` | At most 0.0003 of a point and 0.0001 of an expression apart, on both systems |
| What is behind a person, `face-test people` | Passed on both systems: the person whole, the room never shown while the model is missing, lost or just back |
| `test-face-module.py` on the real graphics card, with rooms under a crown | Passed |
| The new looks (streamerz-obs 0e9e692 and after): `ctest`, its Python tests, Windows compile, 12 shaders for Direct3D | 16 and 10 passed, clean |
| `face-test bench 1920 1080 60 3` with Lynx, Aviators, Petals, Ember | No late picture, 0.3 to 0.8% of the processor, 1 to 7.6 ms of the card with a build running beside it |
| The same looks on the Windows 11 laptop, Direct3D 11: every look against the saved picture, a look of one's own from a folder with accents, 1080p at 60 | Passed; no late picture, 0.1 to 0.7% of the processor, 1.4 to 3.2 ms of the card |
| `python3 -P dev/check.py --windows --fast`, with the new looks in | 16 steps passed |
| `face-page.py` in English and in Portuguese with the light theme, `test-face-module.py` on the real card, with the new looks in | Passed |

Not run: the add-on in a whole OBS on Windows and built by Visual Studio, GitHub's own jobs, and a real camera with a person.

### A look of your own (1.17.0), on Linux with an i7-1355U and Iris Xe

"Before" is the release build without the try-on and the editor. The camera is drawn, in a private OBS with the real add-on
(streamerz-obs dbbdee9).

| Command | Result |
|---|---|
| `python3 -P dev/check.py --windows --fast` | 16 steps passed: 2378 tests, 21 ignored |
| `ui-smoke.py`, then with `--locale pt_BR` | Passed: 35.9 MB in the fast build, 0.00% idle |
| `face-page.py` in English and dark, in Portuguese and light: the gallery, what a look starts from and the editor, wide and narrow | Passed |
| `test-face-module.py` on the real graphics card | Passed: OBS killed with looks on and back, off with no thread left |
| `journeys.py --jobs 1 run make`: a .glb on the head, then on the camera, then on stream | Passed in 8 s of clicks (a minute is the limit), every answer under 200 ms |
| `make-picture`, `make-failure` (a broken model, OBS crashing half way), `make-share` | Passed. The first walk also with two real models, a helmet and sunglasses (`STREAMERZ_GLB=FILE`) |
| `mcp_smoke.py`, `crash.py` (release build) | 133 tools passed; came back after three crashes, stayed closed after the fourth |
| `hidden.py` before and after (release builds) | Alone 6.7 and 6.7 MB, with OBS 13.2 and 13.6 MB, Kick only 6.7 and 6.6 MB; 0.00% idle in all. Its own memory is the same |
| `busy.py --rounds 3` before and after | 22 and 22 us a message, 199 and 211 us with actions; start 14 and 13 ms |

Measured again in turns after the merge: 205 us a message with actions, and 205 with every request taking under 4 KB
instead of 36. The 199 and 211 above are how far runs differ.

Found by these and fixed: a gallery look that couldn't be copied left a page with nothing to press; "Connect to OBS" stayed after OBS came back; the settings
stopped above the end of the page; the start buttons went to the right when they took two lines.

Fixed after it in streamerz-obs (90e3574): the shadow of a model that was moved stayed where the model had been, and a look hung
in the air when a head left. Its 12 tests with the models passed again, in 85 s.

Not run: the editor on Windows (its code is only type-checked), a real camera with a person, a real file dialog (a stand-in portal answers).

### Looks that sit on the face, and a camera that stays quick (1.17.0), on Linux with an i7-1355U and Iris Xe

No real camera, microphone or OBS profile was opened. Cameras are drawn or made of plain pictures, in an OBS of the
test's own (streamerz-obs, `docs/FACE.md` has the tables). The user's own OBS was running beside it.

| Command | Result |
|---|---|
| `face-test latency 30 automatic 30`, then 24, 20 and 15 | The nose is 1.4, 1.3, 1.4 and 1.3 to 1.8 px off in a fast turn at 640 by 480. Before: 10.8, 8.9, 10.6 and 15.2 px. No late picture |
| The same with Always exact, Never delay and Lightest | 1.3 to 1.4 px, 1.3 px, and 10.8 px as before |
| `face-test sync` | The sound stays where it was to 0.1 ms with the camera held back 0, 33 and 67 ms, with no click. With changed times, as first tried, it was 33.3 ms off |
| `face-test cameras`: ten minutes made shorter, a hiccup of 0.4 s every 30 s | A buffered camera, as OBS has it, stays 466 ms behind with and without the filter. One that isn't buffered ends at 33 ms, also the same |
| `face-test cameras hiccup`, at real speed | 399 ms behind after one hiccup, also after hiding the camera. Catch up: 33 ms. By itself: 33 ms, twice |
| The processor during `face-test latency 30 automatic 30`, old and new in turns, three times each | 0.55, 0.43 and 0.60% of all, before 0.58, 0.60 and 0.68%. Lightest 0.47 and 0.48% |
| `tracking-test`, `inference-test`, `face-test life`, `card`, `people`, `long`, `looks`, `python3 -m unittest tests/test_face.py` | Passed |
| `cargo test --profile ci-test --bin Streamerz` | 1992 passed, 21 ignored. The driver of the camera is a stand-in |
| `python3 -P dev/journeys.py --jobs 1 run camera-timing` | Passed, every answer under 200 ms. The pictures were looked at |
| `python3 -P dev/face-page.py --camera`, then with `--locale pt_BR --theme light` | Passed, 1100 and 540 points wide, looked at |
| `test-face-module.py`, OBS killed with looks on and back | Passed. It no longer counts the threads of Qt's pool, which answer requests and come and go |
| `ui-smoke.py`, and with `--locale pt_BR` | Passed: 36 MB in the fast build, 0.00% idle |
| `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --check`, `dev/locale.py check` | Clean |
| `cargo xwin check --features dev-ui` here, `clang-cl` over the add-on and its test | Clean |

Found by the walks and fixed: Keep full speed asked its question without showing it; turning off "Keep the camera quick"
after OBS had restarted left the filter on the camera; the microphone of Advanced read "(none)" where it was Automatic.

Not run: a real camera in a dark room, a real microphone, the walk `face` (it rightly refuses to install the add-on
while an OBS is open), and anything of this on Windows, where it is only type-checked.

### No delay between a look and the face (1.17.0), on Linux with an i7-1355U and Iris Xe

A film of a person who moves the head as fast as they can was played to the filter as a webcam would (30 pictures a second at
720p, 313 different ones). It is a private film and is in no repository. A drawn head does the same in the tests. The add-on
had predicted where the head would be in the window's preview, instead of waiting for the picture's own answer.

| Command | Result |
|---|---|
| `face-test clip FILM TRUTH`, the window's preview | Every picture has its own tracking: 0.5 ms behind, 6 px at worst, 30.4 pictures a second. Before: 19 to 40 ms, 74 to 125 px, 22 to 25 a second |
| The same on stream: Automatic, Always exact, Never delay | 317 of 317 pictures in each, 0.4 ms, 5.4 px at worst, nothing held back |
| The same with the graphics card and the processor busy | Every picture in all three. Before, Never delay had none of its own in 302 of 317 |
| On the processor alone | Always exact: all, 67 ms later. Automatic: all but the first 5 |
| A private OBS on the real card with three heavy pages and the film as its camera | 150 of 150 pictures; 11 ms of 33 a picture; in one run the camera was held back 33 ms |
| The processor in `latency 30 automatic 30`, old and new in turns, twice | 2.4 and 2.5 s, now 2.6 and 2.6 s, of 9.3 |
| `ctest` (18, with the moving head as a webcam, on stream and in the preview), Python 10 | Passed |
| `face-test sync`, `sync dynamic`, `cameras hiccup` | The sound moves with the picture to the sample; an old 1 of 1600 was lost. No delay before a camera's next picture |
| `face-page.py` in English and dark, Portuguese and light, `--camera` | Passed, looked at |
| `journeys.py run`, all 16, the ones over 200 ms again alone | Passed, looked at. OBS was open here, so they ran in a process space of their own |
| `floating-web.py` on Hyprland, Sway, Sway at 150%, X11 with and without a compositor | Passed |

The release build, hidden, by `dev/hidden.py` on Linux: 6.4 MB alone, 13.2 MB with OBS, 6.4 MB with Kick alone, 0.00% idle.
`dev/crash.py`, twice: back in 0.3 s, three reports, closed after the fourth crash and after a quit. It had found two flaws,
now fixed: crashes within one second shared one report, and a program still ending was taken for one still running.

On Windows 11 with a Ryzen 5 5500U, Radeon graphics and the files of OBS 32.1.2, at `e940c073`:

| Check | Result |
|---|---|
| Every picture its own tracking, on stream: Automatic, Always exact, Never delay | 184 pictures each, all with their own; 0.2 ms, 2.8 px at worst, nothing held back |
| The same in the window's preview | 182, all with their own; 0.1 ms, 30.3 a second, 7 ms after OBS |
| A camera at 30, 24, 20 and 15 pictures a second | On the face within 0.8 to 1.6 ms, none late. Lightest, which looks less often: 31 to 48 ms |
| Sound with the picture, late cameras, catch up, on and off, memory, 43 looks | Passed. A look costs 0.9 to 1.1% of the processor, 0.5% with none |
| `face-page.py` in English and in Portuguese and light | Passed, looked at |
| `ui-smoke.py` in both languages | Passed: 7 MB hidden, 0.00% idle |
| Unit tests of the workspace | 2205 passed, 19 ignored |
| `looks.py` | 27 of 28: a nearly empty chat was under the size it asks for, since lowered. It showed the alert of Porthole cut off at the right, now fixed and with a test |

`looks.py` had judged pages without the background they have in OBS. It now draws them over it.

Again on that computer at `dfc3a325`: `cargo build --release --locked` with `STREAMERZ_VERSION=1.17.0` built in 16 minutes
(35.4 MB); `windows-crash.py` passed (back in 0.5 s, three reports, closed after the fourth, 4.3 MB of its own hidden with
OBS, 0.00%); `looks.py` 28 of 28, looked at. On Linux at the same commit, `check.py --fast --windows`: 16 steps passed.

Not run on Windows yet: the floating windows of this code. They need the real mouse on a clear screen.

### The voice with the lips (1.17.0), on Linux with an i7-1355U and Iris Xe

A whole OBS of its own recorded a drawn head that opens its mouth at each second, with a beep in the microphone, while
Streamerz put a look on and off. The recording says when each is seen and heard. The add-on at `e8c6108`:

| `dev/face-sync.py` | Camera held back | The voice waited | The voice from the lips |
|---|---|---|---|
| Tracking on the graphics card: OBS 30 and 60, camera 30 and 24 | 0 | 0.00 ms | 0.00 ms, every beep |
| On the processor, OBS 30 | 0 | 0.00 ms | 0.00 ms, every beep |
| On the processor, which draws OBS too, OBS 60 | 50 ms | 50.00 ms | 0.00 ms; single pictures 17 ms late while a delay begins or ends |

It also found a crash: OBS fell over when a look was taken off while its camera was being drawn. Before the fix two of four
`--shake` runs and one recording met it. Since then none of 1,105 changes in four runs did. `face-test sync` tries it too.
A look taken off and at once on again could leave the microphone without its delay: fixed too, with a test in
`face-test life`. `ctest`: 18 of 18.

The same on Windows 11 with a Ryzen 5 5500U, Radeon graphics and a private OBS 32.1.2:

| Check | Result |
|---|---|
| Tracking on the card and on the processor, OBS 30 and 60 | Nothing held back, the voice 0.00 ms from the lips in every part |
| Six processes burning the processor beside it | The voice 0.00 ms from the lips, single pictures 17 ms late. OBS moved the track without a filter by 21 ms, so a busy run is judged by the lips alone |
| `--shake` twice, 306 changes | Each answered within 98 ms, OBS survived |
| The add-on's own tests | Passed: 184 of 184 pictures with their own tracking in each mode |

### The face and floating code cleaned (1.17.0, 222162a6), on Linux with an i7-1355U and Iris Xe

| Command | Result |
|---|---|
| `python3 -P dev/check.py --fast --windows` | 16 steps passed: 2,400 tests, 21 ignored (they need a real service), Windows type check |
| `floating-test.py` on X11 with and without a compositor, Wayland, Wayland at 150% | Passed. The 72 pictures of the looks are the same to the pixel as before, but for the emote that moves |
| `floating-app.py`, `floating-web.py` on Hyprland, Sway, Sway at 150%, X11 with and without a compositor | Passed. `floating-web.py` took a program built the day before when nobody rebuilt it: it uses the fast build now |
| `face-page.py` in English and dark, Portuguese and light | Passed, looked at |
| `test-face-module.py`, and with `--try-on`, which now looks at the editor's drawn head too | Passed, looked at |
| `ui-smoke.py`, and with `--locale pt_BR` | Passed. The Portuguese one missed a tab beside a release build, and passed alone |
| 196 scenarios on the release build, `crash.py` | Passed, back in 0.3 s |
| `hidden.py`, before and after in turns | The same: 6.6 MB alone, 13.5 to 16 MB with OBS (the swap was full), 6.6 MB with Kick alone, 0.00% idle |
| `busy.py`, before and after | The same: a start in 14 ms, 22 us a message |
| At `6e8ceb08`: `check.py --fast --windows`, `ui-smoke.py` | 16 steps, 2,401 tests; passed |

The same code on Windows 11 with a Ryzen 5 5500U, at `97d44b9a`:

| Command | Result |
|---|---|
| Unit tests, workspace and window | 2,055 and 303 passed, 19 ignored |
| `face-page.py` and `ui-smoke.py`, each in both languages | Passed, looked at. Found a setup step of TikTok that named a button that isn't there, and decimals with a point in Portuguese: both fixed after it |
| `windows-floating.py --only app` | All ten passed |
| Both again at `6e8ceb08`: unit tests, `face-page.py` in Portuguese, `ui-smoke.py` | 2,056 and 303 passed; passed, and both fixes seen |
| The whole `windows-floating.py`, once the firewall's prompt was closed | All passed but "a page with sound", twice: Chromium never answers `play()` for a sound with no source, so the test page could not turn green. The page is fixed |

### The mannequin in the previews (1.17.0, 744d45f2)

| Command | Result |
|---|---|
| streamerz-obs: `ctest`, the Python tests | 19 of 19, 10 of 10 |
| All 43 previews, and heads turned, tilted and with each expression | Looked at. The rooms, the paint and the hats sit on the mannequin |
| `check.py --fast --windows` | 16 steps passed |
| `face-page.py`, `test-face-module.py --try-on`, the journey `make`, `ui-smoke.py` | Passed, looked at |
| `floating-web.py --only chats` on Hyprland, Sway, Sway at 150%, X11 with and without a compositor | Passed with the new test page |
| Windows 11 with a Ryzen 5 5500U: the add-on's tests, the 43 previews, `face-page.py` | All passed, looked at: the same pictures as on Linux |
| Windows: `windows-floating.py` | Found the preview of a page opening on the wrong side: 3 of 3 failed. With `60c4ba12`: 3 of 3 passed, then the whole script |
| At `60c4ba12`: `check.py --fast --windows`, the floating window's tests, `floating-web.py --only chats` on the five desktops above, `ui-smoke.py --locale pt_BR` | 16 steps, 22 tests, all passed |
| The published OBS add-ons 1.2.0, from the release build in an empty home folder | Found, asked for in the window, downloaded and installed, both the module and the face filters. The files match the published checksums |
| Release packaging at `6e8ceb08`: 196 scenarios, `crash.py`, the .deb, .rpm, Arch package, Flatpak and plain program | Passed, opened and looked at |
| Not run | The AppImage (its tool wants a third download), signing, live accounts, GitHub-only checks |

### After the first run on GitHub (1.17.0)

`cargo audit` failed on a notice from the day before (RUSTSEC-2026-0724, zbus), and one test on Windows failed because
another changed the language while it ran. Both are fixed: the notice by its fix in `patches/zbus`, the test by giving
each test a language of its own.

| Command | Result |
|---|---|
| A message with a newer flag to a running release build, on a private D-Bus | Before: it never answered on D-Bus again. After: it answers that message and the next |
| `cargo audit` | No vulnerabilities |
| `check.py --windows` | 21 steps passed |
| 196 scenarios on the release build, `crash.py` | Passed |
| `hidden.py`, before and after | The same: 8 to 9 MB alone, 15.6 to 15.8 MB with OBS (the swap was full), 0.00% idle |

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

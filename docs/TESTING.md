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

What exists today: parsers, formatting, math, storage, secrets, servers. Every bug fixed adds one.

### 2. Conformance scenarios (`tests/scenarios`, headless)

The scenario runner (`src/scenario.rs`) runs actions on the real engine with no window and nothing sent.
For this plan it gets:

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
  by some scenario, or listed in `tests/scenarios/excluded.json` with its reason (out of scope, needs
  hardware...). A new code with neither fails `cargo test`. The excluded list only shrinks.

One file per area: `core`, `logic`, `globals`, `commands`, `twitch-*`, `obs`, `kick`, `youtube`,
`tiktok`, `streamlabs-desktop`, `donations`, `webhooks`, `files`, `quotes`, `spotify`, `servers`.

They run:

- on Linux: `cargo test scenarios` (the `lint` workflow);
- on Windows: `Streamerz.exe --scenario tests/scenarios` in the Windows build job (real Windows), and under
  Wine locally;
- from an assistant: the MCP `run_scenario` tool.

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

### 5. Live checks (`dev/live.py`)

A run with `STREAMERZ_DEV=1` works on a copy of the settings that goes when it ends. Overlays and files made in it
are kept in `dev-kept/<time>/groups` beside the settings it came from, for the last five runs.

Against the real services, with `STREAMERZ_DEV=1` (chat is kept, not sent) and through the MCP tools:
OBS (scenes, sources, filters, recording, screenshots), Twitch, Kick, YouTube and TikTok channels that are
live (chat, events, user cards, emotes), Spotify. What changes a channel (ads, raids, bans, polls,
predictions, title) runs only on the test account, by hand, from a checklist in the script's output.

### 6. Budget (`dev/hidden.py`, `dev/busy.py`, `dev/memory.py`, `dev/stress.py`)

Hidden RSS and idle CPU before and after, in the PR: `dev/hidden.py` measures the last release and this one
side by side (alone, with OBS connected, with only Kick on) and prints the table. The build under test needs
`STREAMERZ_VERSION` set: `STREAMERZ_VERSION=v1.16.0 cargo build --release`. Fakes and scenarios are never part of a normal start:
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

## Version 1.5.0 local verification

Linux, 2026-11-04: formatting and clippy passed, with 420 unit and scenario tests passed and 10 ignored.
TikTok sending was confirmed in a real LIVE chat by the user. Accounts setup and removal, the sending
composer, and narrow and wide screenshots were checked on the hidden display.

Hidden optimized development builds, scratch settings, no Twitch or OBS connection, 30-second samples
at 100 ticks per second:

| Build | RSS across three runs (KiB) | Idle CPU ticks per run |
| --- | --- | --- |
| Main (`c48ffb4`) | 28,344 to 29,044 | 0 |
| Version, sending not set up | 28,788 to 29,300 | 0 |

These disconnected measurements do not verify the hidden Twitch + OBS budget of less than 25 MB.
Windows runtime verification remains pending. The local Windows check could not run because the
Windows Rust toolchain was unavailable.

Browser measurements must first verify that the extension is connected and its TikTok tab is open.
An initial idle run failed this check because Developer mode was off in the lab profile; its readings
are discarded. Measure the tab and extension worker separately from shared browser, network and GPU
processes. Linux PSS accounts proportionally for shared pages; browser Task Manager memory figures use
a different definition and should not be compared directly with PSS.

With sending confirmed connected, the TikTok renderer measured 105.60 MiB PSS and 0.57% of one CPU
core in the first 60-second sample, then 96.04 MiB PSS and 0.33% in a second sample starting four
minutes later. Streamerz held 30,056 KiB RSS and used zero CPU ticks in both samples. These figures
exclude shared browser overhead and the extension workers. The lab browser also loaded its default
extensions, so worker totals cannot be attributed solely to Streamerz. CPU percentages use the OS tick
rate and elapsed time. The first valid sample started about one minute after the extension connected.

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

- speech recognition: Wine has no SAPI recognizer (`0x80040154`), so Speech to Text says it's not available;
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

## Status

- [x] 1. Plan and baseline: 369 unit tests, 5 of 497 triggers and 20 of 453 sub-actions in a scenario.
- [x] 2. Runner: fakes, platform events, requests, app steps, calls, runs, config, the ratchet.
- [x] 3. Engine core, commands, timers, queues, signals, globals, groups, files, devices, network.
- [x] 4. Twitch: every handled EventSub type and every Helix sub-action.
- [x] 5. OBS Studio and Streamlabs Desktop (sub-actions, events; OBS connect and disconnect over a fake
      obs-websocket server).
- [x] 6. Kick, YouTube, TikTok (sub-actions, events; Kick's Pusher and YouTube's chat over fake servers).
- [x] 7. Donations, shops, webhooks (with their signature checks), Discord, IFTTT, pronouns, remote.
- [x] 8. Spotify (through the real adapter to a local server), song requests, countdowns.
- [x] 9a. Windows: the scenarios run on the exe in the Windows build job.
- [x] 9b. Windows under Wine locally: `dev/windows.sh scenarios` cross-builds the exe as CI does
      (cargo-xwin, MSVC, release) and runs every scenario on it.
- [ ] 10. Connections and polling: Twitch EventSub sessions, raids, ads, viewer counts, present viewers,
      7TV/BTTV emote changes, YouTube monitoring and statistics, TikTok connection and stream, Streamlabs
      Desktop connection, remote instances, TreatStream, local Spotify (`todo` in `tests/excluded.json`).
- [x] 11. Parity with the real Streamer.bot: dropped triggers, file watcher and tail arguments, append
      newlines, the Stream Deck server (8059) and its pushes, GetActions.
- [x] 11a. Triggers that were never fired now are: File Watcher, File Tail, Process Started/Stopped,
      MIDI In, Stream Deck, Speech to Text, Toast Clicked, Clipboard Changed, Custom Webhook (local
      `POST /webhooks/<name>`), Remote Instance; MIDI Out, Stream Deck pushes and Send Remote Trigger now
      do what they say; shops pass Streamer.bot's argument names.
- [x] 11b. Windows under Wine, all of it: 376 unit tests built for Windows, 146 scenarios, the UI smoke
      and the OS paths (`dev/windows.sh tests`, `scenarios`, `smoke`, `live`), and live Twitch, Kick and
      YouTube chat read by the exe. Found and fixed: Run a Program kept the `\r` of Windows line endings
      in its output variables; wineserver crashed on SendInput of a registered hotkey; the Windows-only
      lint and dead code warnings; empty Windows error messages.
- [ ] 12. Live checks script and checklist.

Every sub-action the engine runs is in a scenario; the others are checked to be skipped. Every trigger is
in a scenario, a named unit test, or `tests/excluded.json` with why.

### TikTok convenience follow-up

The separate TikTok login and DevTools browser driver were removed. The browser extension supplies the
account, transient reader cookies, signed channel search and sending. Its own offscreen frame replaces
the visible helper tab. `node --test dev/tiktok-extension.test.mjs` checks context sharing, read recovery,
cleanup, session-cookie filtering, login redirects, logged-out resource use and no automatic send retry.
The lint workflow runs these checks alongside the Rust suite. The WebSocket integration test covers
pairing, signed search routing, readiness, session invalidation and disconnection.

Live Linux checks: signed search returned real users through Streamerz, and the offscreen frame's chat
request posted `:)` with HTTP 200 and TikTok status code 0. There were zero visible TikTok tabs. Search
recovered after deliberately discarding the offscreen document. Closing all lab browser windows left
its extension running in the background. The lab session subsequently became unavailable; the new checks report a
required login and avoid loading a full page while logged out. The accepted send was not independently
confirmed through retained chat, which was off in that scratch configuration. Windows runtime checks
and authenticated background memory profiling remain pending.

Final disconnected optimized development sample: 29,564 KiB RSS, unchanged over 30 seconds, with zero
CPU ticks (100 Hz). This does not establish the authenticated browser cost or the Twitch + OBS budget.

Final verification: 420 Rust tests passed, 10 ignored; eight extension lifecycle tests passed. Formatting,
clippy, locale validation, documentation tests, narrow and wide Accounts screenshots, populated channel
search, setup cancellation and the full UI smoke passed. Screenshot and live-test artifacts remain
outside the repository.

### TikTok account and chat audit

Linux, 2026-11-05: 426 Rust tests passed, 10 ignored; eight extension lifecycle tests passed. Formatting,
clippy, locale validation and the full UI smoke passed. The smoke checks the single browser-account
popup, idle popup CPU, TikTok in Message all, and the Send Message form without bot or fallback controls.

Narrow and wide screenshots verified browser-account pictures, the channel picture, the account popup,
Message all, mention replies and native sticker previews. A development reply captured
`@actual.handle :)` with `bot: false`; this follow-up sent nothing to a real chat. The WebSocket test
covers a missing passport avatar filled through signed search and clearing the picture and role when
the session changes. Native stickers remain receive-only; Unicode emoji can be sent.

The open account popup used three CPU ticks over 10 idle seconds after its avatar loaded (100 Hz).
It refreshes only when account data or pictures change.

The final hidden, disconnected optimized development sample held at 28,724 KiB RSS for 30 seconds,
with zero CPU ticks (100 Hz). This does not verify authenticated browser usage or the Twitch + OBS
budget. Windows runtime checks and authenticated background memory profiling remain pending.

### TikTok capability audit

Linux, 2026-11-05: the optimized serial suite passed 500 tests (13 ignored); nine extension tests
passed. Formatting, clippy with warnings denied, locale validation and the full UI smoke passed.
The first parallel debug run saw a locale catalog mismatch while another checkout shared its build
artifacts and a Twitch timeout assertion; the optimized serial run passed both.

Wire fixtures verify packed and unpacked 64-bit deletion IDs, chat pins, pause/resume and numeric room
IDs. Handler tests verify deletion and pin synchronization, stale cancellation rejection, pause event
deduplication and stream state. A WebSocket fixture verifies the browser room endpoint and its signed
lookup routing. Request tests cover dev-only event injection and authenticated state access. The extension
fixture checks that only the allowed session/device cookies reach the native reader, without a page load.

An isolated native UI fixture on DISPLAY=:99 verified pins and pause notices at 1100 and 540 pixels,
deleting the pinned message, resuming, an oversized draft retained after validation, and an accepted
`:)` captured only in development output. No real chat message was posted during this audit.
Artifacts are in /tmp/ttlab/possibilities-*.png; the complete smoke is in /tmp/szsmoke.

The new incoming event types and the browser fallback have fixture coverage. Live moderator deletion,
pin duration units, a real pause/resume and public-challenge fallback remain unverified. Windows runtime
and the hidden Twitch + OBS resource budget remain pending. See [TIKTOK.md](TIKTOK.md) for capabilities
and unsupported operations.

The shared notice helper now rewraps on host resize using existing UI events. Five focused dialog
tests passed (one ignored), and the smoke checks an open question at 540 and 1100 pixels. The TikTok
validation notice was also inspected at both widths with its draft intact.

Hidden, disconnected optimized development samples (30 seconds, 100 Hz): before this audit,
37,852 KiB RSS; final build, 38,820 KiB RSS. Both stayed stable and used zero CPU ticks. The final
workspace also contains concurrent MCP changes, so this comparison does not isolate the TikTok code.
The existing integration budget is not established by these disconnected samples.

### Automation editors, reference and TikTok gifts

Linux, 2026-11-05: 520 Rust tests passed, 13 ignored. Formatting and clippy with warnings denied
passed. All 951 registered entries have an indexed built-in reference, with nonempty Fields and
Arguments sections and When for triggers. Additional documentation checks cover Spotify outputs
and the absence of the misleading external-documentation hint. Eleven extension tests passed.

Gift fixtures cover exact IDs, inclusive total coin bounds, combo completion, legacy update behavior,
sparse event metadata, changing rooms/accounts, failed and empty catalogs, stale replies and a signed
browser request carrying the current room. Connection tests cover cancelling a slow catalog request,
releasing pending browser calls and clearing the old room before a new channel lookup completes.
No authenticated live gift list or real gift delivery was available in this isolated run.

All 54 MCP tools passed the isolated stdio smoke. The general UI smoke passed, and
`dev/automation-smoke.py` checked gift editing, Help, matching preview, a no-settings trigger,
duration editing and inserting a real event value at 1280 by 820 and 760 by 620. Screenshots were
inspected on DISPLAY=:99. The forms keep unknown fields and unchanged imported representations;
execution tests distinguish reported failures, skipped operations and successful runs.

Windows cross-target type-check passed. Native Windows runtime checks remain
pending. OBS and the reference application are installed, but their local services were not listening
during this run; these results do not establish connected live-service behavior.

The final hidden, disconnected optimized development sample used 40,916 KiB RSS before opening
editors and 62,824 KiB after the screenshot/editor checks, with zero CPU ticks over five idle seconds.
Private dirty memory was 7,404 KiB before and 8,268 KiB after. These compare states within one build;
earlier builds were sampled in different states and do not provide a comparable version baseline.
The required hidden Twitch + OBS before/after measurement and the 25 MB budget remain unverified;
these disconnected RSS samples are already above that target. Final screenshots and metrics are in
`/tmp/streamerz-automation-ui-5wwp7qvi`; the general smoke is in `/tmp/szsmoke`.

### Version 1.6.0 cleanup review (2026-11-08)

The version stays open on `release/1.6.0`. No push, pull request, tag or release was created.
Removal evidence, review scope and release blockers are in [REVIEW_1.6.0.md](REVIEW_1.6.0.md).

| Check | Result |
|---|---|
| `cargo fmt --check` and `cargo clippy --all-targets --locked -- -D warnings` | Passed, including the commit hooks for each change. |
| `cargo test --profile ci-test --locked` | 533 passed, zero failed, 13 ignored. |
| Four ignored automatic UI tests, run separately on DISPLAY=:99 | Passed: wrapped help, grid redraw, rapid sidebar folding, JSON draft preservation. |
| `node --test dev/tiktok-extension.test.mjs` | 12 passed. Includes idle cleanup and the extension-origin restriction. |
| `node dev/test-subathon-overlay.cjs` | Passed. |
| `python3 -P -m unittest discover -s dev -p 'test_*.py'` | Six passed. Covers instance isolation, publishing-cache failure handling and hostile PR titles. |
| `python3 -P -m compileall -q dev` | Passed (syntax only for optional manual helpers). |
| `python3 dev/locale.py check` | Passed. 28 Portuguese entries still match English, a non-failing translation notice. |
| `actionlint` 1.7.12 | Passed. Shellcheck was not installed, so its optional embedded-shell analysis was not run. |
| Staged secret scanner | Passed for every commit. |
| `python3 dev/scan_secrets.py --history` | Failed: nine existing personal-path findings in historical memory results. No suppression or history rewrite. |
| `cargo audit` 0.22.2 | Exit 0, with five allowed advisory warnings listed in the review. |
| Linux release build and `--scenario tests/scenarios` | Passed, all 149 scenarios. Platform exclusions are printed by the runner. |
| `dev/appimage.sh dev` | Failed on this Arch host's library format and linuxdeploy's old strip. |
| `NO_STRIP=1 dev/appimage.sh dev` | Passed, created the AppImage and zsync file. |
| AppImage with `APPIMAGE_EXTRACT_AND_RUN=1`, scenarios | Passed, all 149 scenarios. |
| `cargo xwin check --all-targets --locked --target x86_64-pc-windows-msvc --target-dir target/xwin` | Passed. |
| Windows MSVC release build and executable icon check | Passed. Cross-linking reports missing optional MSVC debug symbols, not a build failure. |
| Windows executable, scenarios under Wine | Passed, all 149 scenarios. |
| Windows unit tests under Wine | 519 passed, zero failed, 11 ignored, with four test threads. |
| `python3 -P dev/smoke.py target/fast/Streamerz` | Passed, every page, menus and card. Screenshots in `/tmp/szsmoke`. Visual inspection found a narrow three-button dialog defect that the smoke's text bounds check misses. |
| `env -u WAYLAND_DISPLAY DISPLAY=:99 python3 -P dev/mcp_smoke.py target/fast/Streamerz` | Passed three consecutive runs after `cargo build --profile fast --features dev-ui`. Exercised all 98 advertised tools, including a Chromium overlay screenshot and silent WAV playback. Each run reported the known `voice_install` and `voice_remove` request ID bug. |
| `python3 -P dev/automation-smoke.py target/fast/Streamerz` | Passed. Narrow and wide editor screenshots in `/tmp/streamerz-automation-ui-grse2dbq`. |
| Settings restart-state and narrow/wide screenshots | Passed through `dev/memory.py --visit-settings`, in `/tmp/streamerz-settings-final/off`. |
| Native Windows UAC, Linux polkit/sudo installation, signing and store publication | Not executed. Requires native/manual or external-service verification. |
| GitHub permissions, artifact reuse and publication | Not executed. No Actions usage was triggered. |

The first Windows unit run aborted on a misaligned file notification. A checked byte parser and packed
record fixture fix that crash without adding allocation to event parsing. The next run completed with
517 passing tests and one failing log assertion: another test had cleared the shared history. The test
helper now uses the application's existing thread-local capture, with a regression that clears shared
history while preserving the test's own log. Both suites were rerun after these fixes.

The automatic Linux suite keeps 13 tests ignored by default. Four automatic UI tests were run explicitly;
the remaining ignored cases are manual dialogs/notifications, Spotify/live-chat checks, a benchmark,
and type/coverage report generators. They were not silently counted as passed.

A disconnected optimized development sample used 39,964 KiB RSS after 50 synthetic messages and zero
CPU seconds over 15 idle seconds. Settings were also checked at 700 and 1200 pixels. An older release
binary did not complete the same development-isolation harness, so there is no comparable version
baseline. The required hidden Twitch + OBS measurements and 25 MB budget remain unverified.

The aggregate `dev/check.py --windows` run found the historical scanner failure and Python import-path
pollution in the new publishing test. The test now restores `sys.path`; the six Python tests pass on
rerun. Final Rust and Windows results in the table supersede earlier diagnostic runs. The known history-scan
failure means this version is not yet CI-clean. Live browser accounts, authenticated store uploads,
notification interaction and connected service behavior have not been established by the fixtures.

Final release candidates were also built with `STREAMERZ_VERSION=v1.6.0` on Linux and for MSVC.
Both binaries and the packaged AppImage passed all 149 scenarios. The Windows PE resources contain
Streamerz as ProductName and FileDescription, with FileVersion and ProductVersion both `1.6.0.0`;
the four-size executable icon check passed. AppImage packaging still required `NO_STRIP=1` locally.
Commitlint passed over every local version commit. The working tree was clean after recording results.

## Remaining bundled overlay examples (2026-11-13)

Subathon now comes from `assets/examples/subathon`, including its editable countdown actions; the Rust
builder and old page are removed. Emote wall, Top gifters, Credits roll and Song request queue complete
the 19 bundled examples. The separate Song requests (Spotify) action builder migration remains tracked
in `PLAN.md` as 9d. No commit, push, release or GitHub workflow was run for this work.

| Command or check | Result |
|---|---|
| `cargo test --locked` | 594 passed, zero failed, 8 ignored. Includes the scenario suite and queue topic coverage with the fake Spotify service. |
| `cargo test --locked examples::` | Final focused rerun: 5 passed. Includes package/share checks for all 19 examples, Subathon import/export, and gift totals with the page closed, duplicate bomb notifications, separate viewer IDs and saved periods. |
| `node dev/test-subathon-overlay.cjs` | Passed. Deadline, pause, expiry, clock ID changes and Test isolation; a paused or finished clock schedules no timer. |
| `node dev/test-examples.mjs` | 285 checks passed. Installs every example, exercises live settings and Test, checks JavaScript errors, captures normal/narrow sources, and verifies that preview data does not change saved totals. |
| `node dev/test-overlays.mjs` | 43 checks passed, including permissions, chat history, topic replay, page calls and file ranges. |
| `cargo fmt --check` and `git diff --check` | Passed. |
| `cargo clippy --all-targets -- -D warnings` | Passed. |
| `cargo clippy --all-targets --features dev-ui -- -D warnings` | Passed. |
| `cargo build --profile fast --features dev-ui --locked` | Passed. |
| `cargo xwin check --features dev-ui --target x86_64-pc-windows-msvc --target-dir target/xwin` | Passed. Native Windows runtime was not exercised. |
| `python3 -P dev/locale.py check` | Passed. 33 of 1,368 Portuguese texts still match English. |
| Secret scanner rules against `git diff HEAD` plus untracked text files | Zero findings, without staging the existing working changes. The normal scanner only examines staged changes, so its empty result alone was not used. |
| `env -u WAYLAND_DISPLAY DISPLAY=:99 STREAMERZ_SMOKE_PORT=8098 python3 -P dev/ui-smoke.py` | Passed. Shared forms, pages, cancellation, menus, renderer exit and backend access. |
| Same UI smoke with a private executable copy and `--out target/ui-smoke-examples-private` | Passed. Hidden backend: 8,632 KiB RSS, 0.00% of one CPU core over five seconds, after renderer exit, without live connections. |
| Native Examples dialog, using `StreamerzUi` bounds and window captures on `DISPLAY=:99` | Inspected at 1,100 x 800 and 540 x 700. New rows appear and fit the shared list. |

Browser tests used an isolated development instance on WebSocket 8095 and HTTP 7495, with
`STREAMERZ_DEV=1`, a fake Twitch broadcaster with an empty token and `manualConnect: true`, and
`window.chat.saveHistory: true` for the history regression. No real account token was supplied. The
local Spotify app supplied the Now playing check; authenticated live song requests and real gift
notifications were not exercised. Request, removal, playback and clear behavior for the queue topic
were exercised with the existing fake music service. The queue refresh is driven by the existing local
media watcher, only with Spotify enabled, a queue listener and pending requests; it adds no task or
polling timer.

The first full Rust run reproduced the previously reported category-test failure: another test had
remembered Just Chatting in the shared catalog. The catalog fixture now starts empty and its writers
use the shared test lock. A later full run passed. The request/export test now installs Subathon
through the asynchronous overlay request instead of the removed action-template builder.

The example browser harness now closes its Chromium targets, so finished pages release their feeds
and do not keep running while later examples are checked. The gifters fixture uses its own period,
since Subathon's earlier gift check also runs the leaderboard actions. A topic-change check reopens
the queue page before sending Test, so the initial live replay has settled.

Screenshots are in `/tmp/szoverlay/example-*.png`; the gallery captures are
`/tmp/szoverlay/example-gallery-1100.png` and `example-gallery-540.png`. Smoke output and memory maps
are in `target/ui-smoke-examples-private`. The first smoke used the same executable as another running
development instance and measured 31,904 KiB, including 24,720 KiB mapped from that executable. The
private copy avoids that shared-file effect; it reuses the same build, without rebuilding it. These are
synthetic disconnected measurements, not the required connected Twitch + OBS version baseline.

Version closure remains open: connected service profiling, native Windows behavior, release packaging,
signing/store checks and GitHub artifact reuse/publication were not performed in this task. The full
`python3 -P dev/check.py` release/push gate was not run; no push was requested.

## OBS output discovery and control (2026-11-13)

Scope: backend and MCP only. Accounts and the Stream page were not changed for this task.
Tests used OBS Studio 32.2.2 with obs-websocket 5.7.4 on `DISPLAY=:99`, temporary settings and
plugin directories under `/tmp/streamerz-outputs-research`. The existing desktop OBS instance was
not configured, restarted or used to publish. Test streams went only to loopback FFmpeg receivers.

Commands and results:

- `cargo fmt --check`: passed.
- `cargo clippy --all-targets -- -D warnings`: passed.
- `cargo test --profile ci-test core::outputs --locked`: six passed, one integration test ignored.
  Covers source-specific request parameters, filtering recordings, duplicate output names, connection
  identity, unknown versus stopped state, platform hints, omission of service secrets, partial errors,
  selected main start confirmation, failed-main handling, stop ordering and subscription cleanup.
- `cargo test --profile ci-test --locked`: 600 passed, nine integration tests ignored.
- `python3 -P dev/locale.py check`: passed (33 existing Portuguese texts still match English).
- `STREAMERZ_TEST_OBS_PORT=14457 STREAMERZ_TEST_OBS_LOCAL_STREAM=1 cargo test --profile ci-test
  real_obs_discovery_through_shared_dispatcher --locked -- --ignored --nocapture`: passed. Stock OBS
  discovery, authentication denial, selected main start confirmation, actual active state and stop request
  through the shared dispatcher. OBS logged a successful connection to the loopback RTMP receiver and
  output frames. The opt-in local-stream test requires an isolated profile configured for a local receiver.
- `STREAMERZ_TEST_OBS_PORT=14456 STREAMERZ_TEST_OBS_VENDOR=aitum-multistream cargo test --profile
  ci-test real_obs_discovery_through_shared_dispatcher --locked -- --ignored --nocapture`: passed.
  Real Multistream 1.0.9 returned the configured destination and Vertical 1.6.7 returned its status.
  Both Main and Aitum Vertical canvases were found.
- `STREAMERZ_TEST_OBS_PORT=14455 STREAMERZ_TEST_OBS_VENDOR=aitum-stream-suite cargo test --profile
  ci-test real_obs_discovery_through_shared_dispatcher --locked -- --ignored --nocapture`: passed for
  the Stream Suite 1.2.5 API and main stream discovery. The isolated plugin had an empty configured-output
  list despite the seeded profile. Its destination start/stop was not verified. An earlier attempt to
  start the main stream in that instance timed out waiting for confirmation; it was not counted as live.
- Temporary protocol exercise against Multistream 1.0.9: passed. Started the main stream, received
  frames in FFmpeg, requested the selected plugin output, received frames in a second FFmpeg receiver,
  read both runtime outputs as active and requested plugin stop, then main stop. This checks the real
  vendor API; source-specific backend routing is covered by the unit tests above. The receiver needed
  time for the next keyframe when joining a shared encoder. Earlier receiver setup errors and a short
  receiver deadline were corrected before the passing run.

Remaining verification: Stream Suite configured-destination start/stop, Vertical destination start/stop,
the Multi-RTMP websocket fork on a real installation (fixture coverage only), Windows runtime and
cross-check, release packaging, signing, stores, GitHub-only artifact reuse, and the version's hidden
Twitch + OBS RSS/idle CPU comparison. No version was closed or pushed. There is no new idle task,
connection or periodic refresh in the output adapter. No UI change needed a screenshot for this task.

Shared check run: `python3 -P dev/check.py` completed with four failures. Rust tests, CI-profile
Clippy, formatting, locales, Subathon browser test, six Python tests and extension packaging passed.
The TikTok extension tests had three failures in existing browser mocks (`chrome.storage.local` is
missing, with asynchronous `URLSearchParams` errors). The history secret scan reported nine historical
findings, unrelated to the output adapter; they were not copied into these notes. `cargo audit` and
`actionlint` were unavailable on PATH, so neither check passed. The staged secret scan passed but did
not cover unstaged work; the scanner was also applied directly to the output-change files, including
the untracked module, with no findings. These unrelated failures and unavailable tools remain open;
no push or release was attempted.

### Persistent OBS plugin installation (2026-11-13)

Installed upstream release binaries in OBS's supported per-user plugin directory,
`~/.config/obs-studio/plugins`, with their data files and locales. Each downloaded package matched its
GitHub release asset's SHA-256 digest and had no missing runtime libraries. No OBS upgrade or privileged
system file changes were needed. Versions: Aitum Multistream 1.0.9, Aitum Vertical 1.6.7, Aitum Stream
Suite 1.2.5 and the Multi-RTMP websocket fork 0.7.4.3-ws0.3. A backup of the previous Plugin Manager
state and an installation manifest live in `~/.local/share/Streamerz/obs-plugin-install-backups`.

The normal OBS Plugin Manager enables Multistream, Vertical and Multi-RTMP; Stream Suite is installed
but disabled because it replaces the older Aitum plugins. The normal desktop OBS log confirms all three
enabled plugins loaded and the Multi-RTMP vendor registered. Separate test configurations under
`~/.local/share/Streamerz/obs-plugin-tests` share the installed binaries but use private scenes, settings
and plugin enablement: the legacy configuration disables Suite; the Suite configuration disables the
older Aitum plugins. Neither configuration copies production credentials.

Both installed-binary discovery tests passed through `StreamerzOutputs` (ports 14456 and 14455, with
`STREAMERZ_TEST_OBS_VENDOR=sorayuki.multi_rtmp` and `aitum-stream-suite`, respectively). The installed
Multi-RTMP fork also passed a local receiver exercise: create a temporary target, configure a loopback
server, start the main stream, receive frames, start that target by ID, receive frames in a second
receiver, read its running state, request stop and delete the temporary target. No public stream ran.

This live test found that released Multi-RTMP 0.7.4.3-ws0.3 uses `isRunning` in its target list/state,
although its README describes `streaming`. The backend now accepts both fields, with a regression
fixture for the actual release format. The first protocol exercise received frames but failed its old
`streaming` assertion; the corrected exercise passed, including stop and target cleanup. Formatting and
`cargo clippy --all-targets -- -D warnings` passed after the adapter fix. `cargo test --profile ci-test core::outputs --locked` also passed after the fix
(six passed, one real-OBS integration test ignored by default). Stream Suite configured destination streaming and Vertical destination streaming
remain unverified; successful module/API loading alone does not count as stream verification.

### Complete output verification (2026-11-13)

Repeatable live test: `env -u WAYLAND_DISPLAY DISPLAY=:99 python3 -P dev/test-obs-outputs.py`.
It uses the installed binaries, generated scenes with a color source, isolated OBS profiles and fixed
loopback RTMP destinations. It never copies production scenes, logins or stream services. `FirstRun`
marks the setup wizard as already completed, and the harness waits for OBS's main window rather than
assuming an open websocket means the plugins finished loading. `src/core/outputs/live_tests.rs` drives
`StreamerzOutputs` through the real backend, not a parallel implementation of its controls. FFmpeg
must receive video frames. Repeated start must be idempotent, selected stop must close that receiver
and leave the main stream live, repeated stop must be idempotent, and final stop must report inactive.
A stale output ID is rejected before anything starts. Temporary instances and receivers are removed.

Initial results: nine live scenarios passed and the browser-enabled Suite test failed. The failure
was fixed and the full matrix repeated below. The final Suite tests all keep obs-browser enabled:

| Scenario | Result |
| --- | --- |
| Stock OBS main stream | Passed |
| Stream Suite horizontal destination | Passed with obs-browser enabled and rendered local-page pixels verified |
| Stream Suite vertical destination on its extra canvas | Passed with obs-browser enabled and rendered local-page pixels verified |
| Aitum Vertical canvas stream group | Passed |
| Multistream horizontal destination sharing the main encoder | Passed |
| Multistream vertical destination | Passed |
| Multi-RTMP websocket fork target by ID | Passed |
| Main stream reconnection after replacing its local receiver | Passed; no second start request |
| Shared encoder requested without selecting the main stream | Passed; acknowledgement stayed unconfirmed and the main stayed stopped |
| Stream Suite with obs-browser enabled on X11 | Passed after the clean-profile startup fix below |

The original browser-enabled Suite failure happened before configured outputs loaded. A plain OBS
browser source also failed with the same fresh profile. A diagnostic browser build showed
`CefInitialize` never returning on the browser thread; running initialization on the main thread
exposed Chromium exit code 28. Passing `--no-first-run` to the installed OBS fixes the fresh-cache
startup flow. This matches the [CEF embedder fix](https://github.com/tauri-apps/tauri/pull/15980)
for Chromium's Linux first-run EULA flow. Rebuilding against the installed CEF alone did not fix it.
The final test uses the original installed browser module and helper, with no replacement, preload,
Qt event-loop override or D-Bus override. No system package was changed.

The harness waits for Suite's configured output to appear, including retrying OBS's temporary
not-ready response, then creates a local browser source and checks screenshot pixels against its
solid green page. This is required for every Suite scenario, including vertical streaming. Browser
hardware acceleration is disabled only in the generated Xvfb profile; `--disable-gpu` and
`--password-store=basic` keep that disposable profile on software rendering and away from the desktop
credential store. The test still fails if the page does not render or local receivers get no video.
The normal OBS keeps Suite disabled because it conflicts with the older Aitum plugins. Its process,
plugins and configuration were not changed during this fix.

Verification found and fixed:

- Multistream's stopped runtime objects disappear from OBS's list. Its existing vendor start/stop events
  now preserve confirmed state, scoped to the connection and cleared on disconnect or profile/scene
  collection changes. No watcher, timer or poll was added. Vertical Multistream runtime names are also
  matched, so the configured destination gets its actual state without a duplicate runtime row.
- A start during native reconnection now waits for the existing `RECONNECTED` event. A stop can cancel
  reconnection even if OBS temporarily reports `outputActive: false`.
- Native OBS and Suite reports of the same canvas are merged by UUID. Multi-RTMP's shared internal
  `multi-output` runtime objects are not exposed as duplicate destinations or paired with a target by
  name. An unrelated runtime label cannot override another plugin's state.
- Missing optional vendors still return their capability result but do not create error-level log noise.
- The TikTok extension test fixture now supplies the browser storage and URLSearchParams APIs already
  used by the extension. All twelve tests pass without asynchronous failures.
- Audit identified Tokio's I/O safety advisory RUSTSEC-2026-0386. Tokio was patched from 1.53.2 to
  1.53.3; the five Linux AsyncFd sites now use its explicit registration API with documented ownership
  guarantees. Existing tests and platform checks passed after the migration. Filesystem watcher tests
  exercise real Linux descriptors; physical input and MIDI devices were not tested.

Final commands and results:

- `python3 -P dev/check.py`, with the verified temporary cargo-audit 0.23.0 and actionlint 1.7.12 on PATH:
  Rust tests **605 passed, 10 ignored**, all scenarios included; CI-profile Clippy, formatting, locales,
  twelve TikTok extension tests, Subathon browser test, fourteen Python tests, workflow validation and
  extension packaging passed. Audit passed with eight unmaintained transitive-dependency warnings
  reporting no fixed upgrade; the Tokio advisory is gone. Ignored service/platform tests are listed by
  the runner and are not counted as passed.
- The shared runner now exits 0. `dev/scan_secrets.py --history` reports nine reviewed legacy home-path
  occurrences across three old commits of `docs/memory-results.json`. The current file was already
  redacted. `dev/secrets-history.json` records exact commit, file, rule and full-line SHA-256
  fingerprints with a reason, without storing the personal path. This preserves published history,
  so the old paths remain in those historical commits. It exempts no credentials, staged changes,
  changed lines, other files or new commits. Reintroducing a path in the current file invalidates
  the baseline. Git errors fail closed. Eight new scanner tests cover these boundaries.
- `cargo xwin check --locked --all-targets --features dev-ui --target x86_64-pc-windows-msvc
  --target-dir target/xwin`: passed. This is type-checking, not Windows runtime or plugin verification.
- The original nine-scenario matrix is in `target/obs-outputs-verification/run-2km30tg5/results.json`.
  The canvas/runtime deduplication checks were also exercised against Suite horizontal/vertical and the
  fork in `target/obs-outputs-verification/run-nl3qjwk2/results.json`, all passed. Each retained test run
  has its OBS and backend logs; the browser-enabled debugger trace is
  `target/obs-outputs-verification/suite-browser-backtrace.txt`.

Not performed: public Twitch/Kick/YouTube/TikTok publication, native Windows plugin/runtime tests,
macOS runtime, release/AppImage packaging, signing, store uploads, GitHub artifact reuse/publication,
and the full version's connected Twitch + OBS RSS/idle CPU comparison. Extension packages were built
locally only. No UI changed in this task. No version was closed, no PR was pushed and no release ran.

Failure-fix verification:

- `python3 -P -m unittest discover -s dev -p test_scan_secrets.py`: eight passed.
- `PATH=<verified temporary tools>:$PATH python3 -P dev/check.py`: exit 0; log in
  `target/obs-outputs-verification/failure-fix-checks.log`, 605 Rust tests and fourteen Python tests
  passed, ten Rust service/platform tests ignored, audit passed with eight maintenance warnings.
- `env -u WAYLAND_DISPLAY DISPLAY=:99 python3 -P dev/test-obs-outputs.py --case suite-browser`:
  passed with installed binaries, exact page pixel `(20, 190, 70)` and full backend stream lifecycle;
  results in `target/obs-outputs-verification/run-bq608kbi/results.json`.
- `env -u WAYLAND_DISPLAY DISPLAY=:99 python3 -P dev/test-obs-outputs.py`: all ten scenarios
  passed after the fix, including actual browser pixels in all three Suite runs. Results:
  `target/obs-outputs-verification/run-f2chvrz2/results.json`; combined log:
  `target/obs-outputs-verification/fixed-full-matrix.log`. All private OBS instances and FFmpeg
  receivers exited; the original desktop OBS remained running. No public stream was started.
- `python3 -P -m unittest discover -s dev -p 'test_*.py'`: fourteen passed after the final harness
  changes. `python3 -P -m py_compile dev/scan_secrets.py dev/test_scan_secrets.py
  dev/test-obs-outputs.py` and `git diff --check` passed.

## Version 1.9.0 local verification

Linux, 2026-11-16, `python3 -P dev/check.py --windows`:

- Passed: `cargo fmt --check`, `cargo test --profile ci-test --locked` (703 passed, 10 ignored), clippy with
  `-D warnings`, ignored-test listing, locale check, the Node tests (TikTok extension, stream check, subathon
  overlay), the Python tests, the secrets scan (current tree and history) and extension packaging.
- First run failed `git diff --check` (a blank line at the end of `twitch-moderation.md`) and
  `cargo xwin check` (`sandbox::app_id` does not exist on Windows, used by the OBS companion launch line).
  Both were fixed; `git diff --check`, `cargo fmt --check` and `cargo xwin check --locked --target
  x86_64-pc-windows-msvc` pass.
- Not run: `cargo audit` and `actionlint` (not installed here), release packaging, the UI smoke, live checks
  on Twitch, Kick, YouTube and TikTok (deferred to the owner), Windows runtime, and the hidden RSS and idle
  CPU measurement with Twitch and OBS connected.

## Version 1.10.0: the overlay studio, sounds and voices

Checked here, by hand and by the checks below, on Linux (PipeWire) with the hidden display (`DISPLAY=:99`).

| Check | Result |
| --- | --- |
| `cargo test --locked` | 809 passed, zero failed, 13 ignored: the setting kinds and their fields, Extra CSS, live controls, the Output settings and the device list, the Sounds page and its Board dock, the Voices and the stand-in espeak-ng, the speech queue and filters, the Alerts tab, rows saved before a column was added, and a scenario for every new code (99302, 99305, 99306, 99320 to 99327, 99881) with an offline voice. |
| `node dev/test-examples.mjs` | 383 checks passed on an isolated instance (WebSocket 8095, HTTP 7495) with espeak-ng on its `PATH`: the new kinds reaching pages (`streamerz.place`, `animate`, `css`, a sound's address and volume, Extra CSS without a reload, Play of an animation, a button's topic), live controls set by request and by their dock, the Scene banner, the Sound board's dock and player, Read chat aloud speaking a message without its link, and an alert rule saying its words aloud while the alert stays. Without a voice on the computer, the two speech checks say they are skipped. |
| Sound Device Changed | A PulseAudio null sink added and removed fired the trigger with `available` True then False; `pactl subscribe` ran only while an action that is on had the trigger, and ended when it was turned off. |
| System voices | The real espeak-ng 1.52 (141 voices), unpacked from its Arch package into a scratch folder and put on the dev instance's `PATH` (not installed): the Voices list, Say with Portuguese of Brazil, two speeches in turn through the request, and the speeches in the browser checks. |
| Window | Every new control and tab checked with screenshots: the setting kinds (presets, parts, the place grid, two-handle range, gradient bar, Keep ratio, code boxes, the gift picker with TikTok's catalog), the Live tab and its dock, the Sounds page's five parts with the real outputs listed by name, the Voices and the Alerts tab with Play this rule. |
| `cargo xwin check --features dev-ui --target x86_64-pc-windows-msvc --target-dir target/xwin` | Passed, with the endpoint notifications (`IMMNotificationClient`) and the Windows speech (WinRT). Not run on Windows itself. |

espeak-ng is not installed on the computer these checks ran on; to run the speech checks, install it
(`sudo pacman -S espeak-ng` or your system's), or put a copy on the instance's `PATH` as above.

### Neural voices, custom voices and effects (phases 12, 14 and 17)

Checked locally on Linux (2026-11-24):

| Check | Result |
| --- | --- |
| `cargo fmt --check` (root and `voice/`) | Passed. |
| `cargo clippy --profile ci-test --all-targets -- -D warnings` (root) and `cargo clippy --manifest-path voice/Cargo.toml --all-targets -- -D warnings` | Passed, zero warnings. |
| `cargo test --profile ci-test -- --test-threads=4` | **816 passed, 0 failed, 13 ignored**: resumable Range downloads with SHA-256 verification (`http::tests`), pure-Rust pitch shifting and echo/radio/robot effects (`voice::effects::tests`), neural catalog hashes/sizes/speakers, fake worker protocol, and `parec` microphone capture round-trip (`voice::neural::tests`), `StreamerzVoice` mixes/clones/consent/effects (`engine::speech::tests`), Voices and Find voices tables, per-row permissions/confirmations, in-place custom voice editing, unsaved previews, in-dialog mic button, download progress model, and license/language/installed filters (`core::voices::tests`), MCP tool validation and dispatch (`mcp::tests`), and all scenarios and i18n checks. |
| `cargo test --profile ci-test -p streamerz-frontend --features test-support` | **52 passed, 0 failed**, including narrow 6-tab Show wrapping (`controls::tabs::tests`), toolbar per-row confirmation lookup, toggle-mode filter logic and progress percentage clamping (`controls::list::tests`), and async form button field population/error handling (`controls::form::tests::ui::press_reply_fills_target_text_field_and_handles_errors`). |
| `cargo test --manifest-path voice/Cargo.toml` | **3 passed, 0 failed** (WAV encoding, Kokoro slot-0 style-vector mixing, `.part` path handling). |
| `cargo xwin check --locked --features dev-ui --target x86_64-pc-windows-msvc --target-dir target/xwin` | Passed, including Windows WASAPI shared-mode `eCapture` microphone recording (`voice::neural::record_mic_wasapi`); type-check only, not run on native Windows. |
| Live `Streamerz-Voice` + `Streamerz` (`target/fast/Streamerz`) | Real `vits-piper-pt_BR-faber-medium-int8` (84 KB WAV, 107.7 MB worker RAM), real Kokoro `kokoro-int8-multi-lang-v1_0` mix with `echo` (127 KB WAV, 322.6 MB worker RAM), real Pocket TTS `sherpa-onnx-pocket-tts-int8-2026-01-26` clone with consent and `radio` (134 KB WAV, 606.3 MB worker RAM), and `unload` (`worker_running=False`, 0 idle CPU ticks in 3 s before and after; disconnected dev-ui hidden RSS 38.84 MB before, 41.34 MB after unload). |
| `dev/ui-shot.py` and `dev/ui-smoke.py` (`en_US` and `pt_BR`, `DISPLAY=:99`, software rendering) | Passed in both `en_US` (RSS 26,024 KiB after Hide) and `pt_BR`; narrow (540x800) and wide (1100x800) screenshots of Sounds > Voices, Sounds > Find voices, Commercial and My language filter toggles, disabled action states and the wrapped Download license/attribution confirmation dialog checked with zero overflow. |
| Non-Cargo CI checks (`git diff --check`, `dev/locale.py check`, `node --test dev/tiktok-extension.test.mjs dev/stream-check.test.mjs`, `node dev/test-subathon-overlay.cjs`, `unittest discover -s dev -p 'test_*.py'`, `dev/scan_secrets.py`, `dev/scan_secrets.py --history`, `dev/package-extensions.py`) | Passed (17 Node tests, 16 Python tests, locales, secrets and extension packages). |

Not run locally: `cargo-audit` and `actionlint` (not installed on this machine), native Windows runtime
and `Streamerz-Voice.exe` build/run, release packaging/signing/GitHub artifact publication, live OBS
alert box capture, and the connected Twitch + OBS hidden RSS/CPU comparison.

### Production readiness audit and bug-detection hardening (2026-11-24)

Additional production audit on `release/1.10.0` before opening the release PR found and fixed:

- Release-build abort on scenario/backend exit (`LocalSet` dropped outside the Tokio runtime, causing
  active Linux `zbus::MessageStream` notification tasks to panic with `no reactor running`): kept
  `rt.enter()` active across `drop(local)` in `src/main.rs` and `src/scenario.rs`, and silenced OS
  notifications during headless scenario runs (`src/notify.rs`).
- `Engine::chatters` returning empty when `save_history` is off (the production default; `cfg!(test)`
  had masked it in `cargo test`, breaking YouTube and TikTok chatter sub-actions in real binaries):
  recorded bounded session chatters (`Seen.name`, `seen_seq`, capped at `max(total, 256)`) even when
  chat history lines are not retained (`src/engine/chatlog.rs`).
- Neural voice worker resilience and cleanup: per-operation timeouts (120 s for unpack/load/speak,
  10 s for control ops), 64 MiB worker audio cap, crash recovery that drops the broken child process
  and resets state on transport/EOF/timeout errors (`src/voice/neural.rs`), 1 GiB extracted-size cap
  in `Streamerz-Voice` archive unpacking (`voice/src/main.rs`), and temporary preview recording
  cleanup (`src/core/voices.rs`).
- CI and automated bug detection: wired all 52 `streamerz-frontend` UI/control tests into
  `.github/workflows/lint.yml` and `dev/check.py` (previously skipped by `default-members = ["."]`),
  preserved `STREAMERZ_VERSION` / `STREAMERZ_VOICE_SHA256` / `STREAMERZ_VOICE_SIZE` across the
  Windows test step in `.github/workflows/build.yml` so Cargo does not recompile `Streamerz.exe` with
  dev metadata before staging, added `Streamerz-Voice` non-empty staging checks, and expanded
  `dev/ui-smoke.py` to exercise Sounds > Voices, Find voices, the Commercial filter toggle and the
  wrapped Download license confirmation dialog.

Final pre-PR local checks on Linux (2026-11-24):

| Check | Result |
| --- | --- |
| `git diff --check`, `cargo fmt --check` (root and `voice/`) | Passed. |
| `cargo clippy --profile ci-test --all-targets --locked -- -D warnings` (root and `voice/`) | Passed, zero warnings. |
| `cargo test --profile ci-test --locked -- --test-threads=4` | **817 passed, 0 failed, 13 ignored** (includes `worker_recovers_cleanly_after_unexpected_crash` and session-chatter check with `save_history = false`). |
| `cargo test --profile ci-test -p streamerz-frontend --features test-support --locked` | **52 passed, 0 failed, 0 ignored**. |
| `cargo test --manifest-path voice/Cargo.toml --locked` | **5 passed, 0 failed, 0 ignored** (includes symlink/path-traversal archive check and unknown-op rejection). |
| `./target/release/Streamerz --scenario tests/scenarios` | **188 of 188 scenarios passed**, exit 0, zero panics. |
| `dev/ui-smoke.py` (`en_US` and `pt_BR`, `target/fast/Streamerz`, `xvfb-run`) | Passed in both locales (`en_US` hidden backend RSS 25,948 KiB after Hide), covering Sounds > Voices, Find voices, Commercial filter toggle and Download license confirmation dialog. |
| `dev/locale.py check` | Passed (`pt_BR`: 51 of 2,915 entries still match English). |
| `node --test dev/tiktok-extension.test.mjs dev/stream-check.test.mjs` and `node dev/test-subathon-overlay.cjs` | **17 passed, 0 failed**; Subathon overlay check passed. |
| `python3 -P -m unittest discover -s dev -p 'test_*.py'` | **16 passed, 0 failed**. |
| `dev/scan_secrets.py`, `dev/scan_secrets.py --history`, `dev/package-extensions.py` | Passed (9 recorded legacy home-path fingerprints in history; 3 extension zips created). |
| `cargo xwin check --locked --features dev-ui --target x86_64-pc-windows-msvc --target-dir target/xwin` | Passed (type-check only). |

Hidden RSS and idle CPU (Linux release build, scratch config, disconnected, 2 samples of 15 s at 100 Hz):

| Build | Binary size | Hidden RSS (KiB / MiB) | Idle CPU ticks (15 s) |
| --- | --- | --- | --- |
| Baseline (`320f067`, pre-studio release build) | 44 MiB | 28,588 to 28,924 KiB (27.92 to 28.25 MiB) | 0, 0 |
| `release/1.10.0` (this branch) | 50 MiB | 32,252 to 32,348 KiB (31.50 to 31.59 MiB) | 0, 0 |

Unavailable / not run locally: `cargo-audit`, `actionlint`, `dpkg-deb`, `rpmbuild`, `flatpak-builder`,
`appimagetool` and `linuxdeploy` (not installed on this machine); native Windows runtime and
`Streamerz-Voice.exe` execution; GPG / SignPath signing and store uploads; GitHub Actions artifact
reuse and publication; live OBS alert box capture; and the connected Twitch + OBS hidden RSS/CPU
measurement.

## Version 1.10.1 bug-hunt and refactor audit (2026-11-26)

Full-codebase bug hunt, test expansion, dependency trimming and shared-helper refactoring on
`release/1.10.1`. No push, pull request, tag or release was created during local verification.

Final pre-PR local checks on Linux (2026-11-26):

| Check | Result |
| --- | --- |
| `git diff --check`, `cargo fmt --check` (root and `voice/`) | Passed. |
| `cargo clippy --profile ci-test --all-targets --locked -- -D warnings` (root, `streamerz-frontend --features test-support`, `--features dev-ui`, and `voice/`) | Passed, zero warnings. |
| `cargo test --profile ci-test --locked -- --test-threads=4` | **1,197 passed, 0 failed, 14 ignored** (up from 817 on v1.10.0). |
| `cargo test --profile ci-test -p streamerz-frontend --features test-support --locked` | **112 passed, 0 failed, 0 ignored** (up from 52 on v1.10.0). |
| `cargo test --manifest-path voice/Cargo.toml --locked` | **5 passed, 0 failed, 0 ignored**. |
| `STREAMERZ_VERSION=v1.10.1 cargo build --release --locked` and `./Streamerz --scenario tests/scenarios` | **192 of 192 scenarios passed**, exit 0 (2 Windows-only scenarios reported unavailable on Linux). |
| `dev/ui-smoke.py` (`en_US` and `pt_BR`, `fast` profile with `dev-ui`, `xvfb-run` on `DISPLAY=:99`) | Passed in both locales (`en_US` hidden dev backend RSS 16,260 KiB, idle CPU 0.00% after Hide); narrow (`540px`) and wide (`1100px`) captures inspected. |
| `dev/locale.py check` | Passed (`pt_BR`: 51 of 2,907 entries still match English). |
| `node --test dev/tiktok-extension.test.mjs dev/stream-check.test.mjs dev/overlays-client.test.mjs dev/overlays-examples.test.mjs` and `node dev/test-subathon-overlay.cjs` | **49 passed, 0 failed**; Subathon overlay check passed. |
| `python3 -P -m unittest discover -s dev -p 'test_*.py'` | **33 passed, 0 failed**. |
| `dev/scan_secrets.py` (staged) and branch-history scan over `main..HEAD` | Passed, zero findings on `release/1.10.1` (full `--all` local scan also sees unpruned temporary worktree branches from earlier rounds). |
| `dev/package-extensions.py` | Passed (3 extension zips created). |
| `cargo xwin check --locked --features dev-ui --target x86_64-pc-windows-msvc --target-dir target/xwin` | Passed (Windows type-check only). |
| `dev/packages.sh v1.10.1` and `NO_STRIP=1 sh dev/appimage.sh v1.10.1` | Passed: standalone binary (`cmp` match), `.deb` (`ar`+`tar` contents checked), `.rpm`, `.pkg.tar.zst` (`tar --zstd` checked), Flatpak OSTree repo (`flatpak repo` checked), and AppImage + `.zsync` (`APPIMAGE_EXTRACT_AND_RUN=1` passed scenarios). |

Hidden RSS and idle CPU (Linux production release binaries, isolated empty config, `DISPLAY=:99`, 30 s sample at 100 Hz, without Twitch or OBS connected):

| Build | Binary size | Hidden RSS (KiB / MiB) | Idle CPU ticks (30 s) | Child processes |
| --- | --- | --- | --- | --- |
| Published `v1.10.0` release | 51,876,744 B (49.47 MiB) | 14,808 KiB (14.46 MiB) | 0 | none |
| `release/1.10.1` (this branch) | 52,203,128 B (49.78 MiB) | 14,892 KiB (14.54 MiB) | 0 | none |

Unavailable / not run locally: `cargo-audit`, `actionlint`, `dpkg-deb` and `rpm` (not installed on this
machine, so `.deb` was inspected with `ar`+`tar` and `.rpm` contents were not inspected with `rpm -qlp`);
native Windows runtime and `Streamerz-Voice.exe` execution; GPG / SignPath signing and store uploads;
GitHub Actions artifact reuse and publication; live service checks against real Twitch, Kick, YouTube,
TikTok, Spotify and OBS accounts; and the connected Twitch + OBS hidden RSS/CPU measurement.

### Follow-up CI release and extension publish fix (2026-11-26)

Local verification on `fix/ci-release-and-extension-publish` (Linux):

| Check | Result |
| --- | --- |
| `git diff --check`, `cargo fmt --check` (root and `voice/`), YAML parse of `.github/workflows/build.yml` | Passed. |
| `cargo clippy --profile ci-test --all-targets --locked -- -D warnings` (root and `voice/`) | Passed, zero warnings. |
| `cargo test --profile ci-test --locked -- --test-threads=4` | **1,198 passed, 0 failed, 14 ignored** (includes `extension_manifests_match_extension_version`). |
| `cargo test --profile ci-test -p streamerz-frontend --features test-support --locked` | **112 passed, 0 failed, 0 ignored**. |
| `cargo test --manifest-path voice/Cargo.toml --locked` | **5 passed, 0 failed, 0 ignored**. |
| `python3 -P -m unittest discover -s dev -p 'test_*.py'` | **35 passed, 0 failed** (includes `ChromeErrorReportingAndVersionSync`). |
| `dev/locale.py check`, `node --test` (49 passed), `dev/test-subathon-overlay.cjs`, `dev/package-extensions.py`, `dev/scan_secrets.py` | Passed. |
| `cargo xwin check --locked --features dev-ui --target x86_64-pc-windows-msvc --target-dir target/xwin` | Passed (Windows type-check only). |
| `GITHUB_OUTPUT=/dev/stdout bash dev/release-version.sh pull_request` | `tag=v1.10.1`, `last=v1.10.0`. |

Unavailable / not run locally: `actionlint` and `cargo-audit` (not installed on this machine);
GitHub Pages artifact upload/deploy timing and GitHub Release creation; live Chrome Web Store,
Microsoft Edge Add-ons, and Mozilla AMO publishing; native Windows execution; and Linux release
repackaging (unchanged since the `release/1.10.1` run above).

## Version 1.10.2 local verification (2026-12-04)

Bug-fix release on `release/1.10.2` (storage, chat layout/pins/emotes/avatars, connections, overlays,
TikTok extension 1.4.2, MCP, Windows/updates, release workflows, and cache hardening).

Final pre-PR local checks on Linux (2026-12-04):

| Check | Result |
| --- | --- |
| `git diff --check`, `cargo fmt --check` (root and `voice/`), YAML parse of all `.github/workflows/*.yml` | Passed. |
| `cargo clippy --profile ci-test --all-targets --locked -- -D warnings` (root, `--features dev-ui`, and `voice/`) | Passed, zero warnings. |
| `cargo test --profile ci-test --locked` | **1,316 passed, 0 failed, 14 ignored** (up from 1,198 on v1.10.1). |
| `cargo test --profile ci-test -p streamerz-frontend --features test-support --locked` | **154 passed, 0 failed, 0 ignored** (up from 112 on v1.10.1). |
| `cargo test --manifest-path voice/Cargo.toml --locked` | **5 passed, 0 failed, 0 ignored**. |
| `STREAMERZ_VERSION=v1.10.2 cargo build --release --locked` and `target/release/Streamerz --scenario tests/scenarios` | **192 of 192 scenarios passed**, exit 0 (2 Windows-only scenarios reported unavailable on Linux). |
| `dev/ui-smoke.py` (`en_US` and `pt_BR`, `fast` profile with `dev-ui`, `xvfb-run` on `DISPLAY=:99`) | Passed in both locales (`en_US` hidden dev backend RSS 16,068 KiB, idle CPU 0.00%); live wide and narrow screenshots checked on `DISPLAY=:99` against Twitch, Kick and TikTok. |
| `env -u WAYLAND_DISPLAY TMPDIR=/tmp xvfb-run -n 99 -s "-screen 0 1600x1200x24" python3 -P dev/mcp_smoke.py target/fast/Streamerz` | Passed: 98 MCP tools, stdio protocol, authoring round trips and integration errors. |
| `dev/locale.py check` | Passed (`pt_BR`: 51 of 2,924 texts still match English). |
| `node --test dev/tiktok-extension.test.mjs dev/stream-check.test.mjs dev/overlays-client.test.mjs dev/overlays-examples.test.mjs` and `node dev/test-subathon-overlay.cjs` | **82 passed, 0 failed** (24 extension, 3 stream-check, 55 overlays); Subathon overlay check passed. |
| `python3 -P -m unittest discover -s dev -p 'test_*.py'` | **42 passed, 0 failed**. |
| `dev/scan_secrets.py` (staged) and branch/working-tree history scan over `HEAD` + diff | Passed, zero findings (full local `--all` scan also sees unpruned temporary worktree branches from earlier rounds that are not in `HEAD` or `origin`). |
| `cargo audit` | Passed (exit 0; 10 allowed warnings: 9 unmaintained transitive crates with no fixed upgrade and 1 yanked `pin-project-lite` 0.2.17). |
| `dev/package-extensions.py` | Passed (Chrome, Edge and Firefox extension zips built for version 1.4.2). |
| `cargo xwin check --locked --target x86_64-pc-windows-msvc --target-dir target/xwin` (default and `--features dev-ui`) | Passed (Windows type-check only). |
| `sh dev/appimage.sh v1.10.2` and `dev/packages.sh v1.10.2` | Passed: standalone binary (`cmp` match), `.deb` (`ar`+`tar` checked), `.rpm` (non-empty), `.pkg.tar.zst` (`tar --zstd` checked), Flatpak OSTree repo (`flatpak repo` checked), and AppImage + `.zsync` (`APPIMAGE_EXTRACT_AND_RUN=1` passed all 192 scenarios). |
| `GITHUB_OUTPUT=/dev/stdout bash dev/release-version.sh pull_request` | `tag=v1.10.2`, `last=v1.10.1`. |

Hidden RSS and idle CPU (Linux production release binaries, isolated empty config, `DISPLAY=:99`, 30 s sample from `t=20s` to `t=50s` at 100 Hz after startup settle, without Twitch or OBS connected):

| Build | Binary size | Settled RSS (`t=20s`) | Post-update-check RSS (`t=50s`, `RssAnon`) | Idle CPU ticks (30 s) | Child processes |
| --- | --- | --- | --- | --- | --- |
| Published `v1.10.1` release | 51,749,640 B (49.35 MiB) | 14,888 KiB (14.54 MiB) | 20,452 KiB (19.97 MiB; 4,088 KiB anon) | 0 | none |
| `release/1.10.2` (this branch) | 51,364,224 B (48.98 MiB) | 15,244 KiB (14.89 MiB) | 20,960 KiB (20.47 MiB; 4,260 KiB anon) | 0 | none |

Unavailable / not run locally: `actionlint`, `dpkg-deb` and `rpm` (not installed on this machine, so
`.deb` contents were checked with `ar`+`tar` and `.rpm` contents were not inspected with `rpm -qlp`);
`voice/` release build (untouched in 1.10.2; `voice/` debug tests and clippy passed, while a local
release link of `zstd-sys` hit SIGKILL); native Windows runtime and `Streamerz-Voice.exe` execution;
GPG / SignPath signing and store uploads (Chrome Web Store, Edge Add-ons, Mozilla AMO); GitHub
Actions artifact reuse, Pages deploy and Release creation; and the connected Twitch + OBS hidden
RSS/CPU measurement.

### CI caching speedup and decoupled extension publishing (2026-12-04)

Local verification on `ci/cache-speedup-and-decouple-extensions` (no Rust/runtime changes; no version bump):

| Check | Result |
| --- | --- |
| `git diff --check`, YAML parse of all `.github/workflows/*.yml` | Passed. |
| `cargo fmt --check` (root and `voice/`) and `cargo clippy --all-targets --locked -- -D warnings` | Passed, zero warnings. |
| `python3 -P -m unittest discover -s dev -p 'test_*.py'` | **47 passed, 0 failed** (covers per-store publish tracking, `--stores`, partial retry skipping, AMO-submitted retry, manual-only workflow check, separated `rust-cache` keys, `Streamerz-Voice` binary caching, and paginated cache cleanup). |
| `python3 -P dev/package-extensions.py` and `dev/scan_secrets.py` (staged) | Passed. |
| `GITHUB_OUTPUT=/dev/stdout bash dev/release-version.sh push` | Empty output (confirms `ci:`/`test:`/`docs:` commits do not trigger a release on `main`). |

Unavailable / not run locally: `actionlint` (not installed locally), live GitHub Actions runner cache
hit timings (verified on the PR run), and live Chrome Web Store, Microsoft Edge Add-ons and Mozilla
AMO uploads.

### CI: warm caches on main, parallel checks and extension credential checks (2026-12-05)

Every run before this started cold: all caches were saved under the pull request that made them
(`refs/pull/80/merge`), a pull request can read only its own caches and main's, and main never saved one
(a merge publishes the pull request's files without building). Now only main saves Rust caches, `warm-*`
jobs refresh them after merges that build nothing, lint runs on main too, Windows unit tests run beside
the release build (`ci-test` profile, no LTO), clippy and the script tests run beside the unit tests, and
the weekly cleanup keeps main's caches and the extension publish state.

The two extension publish failures (2026-11-26 and 2026-12-04) were credentials, not code: Chrome's
refresh token was refused (`invalid_grant`) and AMO asked for its distribution agreement to be accepted.
`dev/publish-extensions.py --check` now signs in to each store without uploading, every Monday
(scheduled), so that shows up before a release; store calls time out after 60 seconds and are tried again
after network errors, 429 and 5xx; AMO validation may take up to 10 minutes.

| Check | Result |
| --- | --- |
| `actionlint` 1.7.7 on every workflow | Passed. |
| `python3 -P -m unittest discover -s dev -p 'test_*.py'` (no Rust build, as the new `scripts` job) | Passed, including new tests for main-only cache saves, the Windows test job, cache cleanup, retries, the AMO agreement hint and `--check`. |
| `node --test` extension, stream-check and overlay tests (no Rust build) | 82 passed. |
| Cache cleanup logic on the repository's real cache list | Keeps main's and current pull request caches; drops replaced main copies and legacy sccache entries. |

Each workflow ends in one gate job (`lint-ok`, `build-ok`) that main's ruleset requires with the
security jobs; lint runs on every pull request and checks the languages, so no required check waits on a
path filter. The Firefox check also tries an empty upload (it creates nothing) to see whether AMO's
agreement still waits. `dev/chrome-token.py` makes a new Chrome refresh token in the browser and stores
it with `gh secret set` without showing it.

Not run locally: the workflows on GitHub's runners (the first pull request run shows the timings) and
live store calls.

## Version 1.11.0 Streamerz account local verification (2026-12-04)

Native Linux journey from `streamerz-web` (`npm run test:integration` with `STREAMERZ_TEST_BINARY`, `STREAMERZ_TEST_PACK_KEY` and
`STREAMERZ_OBS_PROBE=dev/check-overlay-obs.py`) against local GoTrue, Mailpit, PostgREST and the Worker, on `DISPLAY=:99`:

- Two clean installs (light and dark) sign in through the browser with a real email code and approve the device.
- The light install backs up; the dark install restores it and reads back `light` through `core_read settings`.
- A creator-granted signed pack installs through My packs, renders in Chromium and in an isolated OBS Browser Source
  (pixel check on the card color), and export of the installed pack is refused.
- Signing out one install leaves the other signed in.
- Found and fixed: the pilot card painted its background on `body`, which OBS Browser Source CSS makes transparent. The card
  now paints its own box (`streamerz-web` `dev/sign-pilot-pack.mjs`, covered by `tests/desktop-packs.test.mjs`). The OBS
  probe now waits while OBS answers "not ready".

Also: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` (1319 passed), `cargo xwin check`
for Windows, and `dev/ui-smoke.py` in en_US and pt_BR (hidden RSS 17356 KiB, idle CPU 0.00%). Open: packaged Windows and
Linux builds against staging, the Secret Service locked/missing paths on a real desktop, and release signature checks.

## Version 1.11.0 desktop theming and idle window (2026-12-05)

| Check | Result |
| --- | --- |
| `cargo test`, frontend `cargo test --features test-support` | 1328 and 159 passed. |
| `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` (both crates) | Clean. |
| `dev/theme-check.py` (X11 and Wayland) | Passed: Omarchy palette and live light switch, portal accent, high contrast (7:1), reduced motion, Desktop colours off, forced dark; idle renderer 0.0 wakeups/s and 0.00% CPU on both. |
| `dev/ui-smoke.py` (`en_US` and `pt_BR`, `DISPLAY=:99`) | Passed in both; hidden backend 10,844 KiB RSS, 0.00% idle CPU. |
| Idle open window, release build, before and after | X11 renderer 62.9 to 0.0 wakeups/s and 0.9% to 0.0% CPU; Wayland renderer 4.1 to 0.0 wakeups/s and 60 to 47 threads. |
| Real desktop | Omarchy (Hyprland) with its current theme: the window took its palette. Live switches are covered by `dev/theme-check.py`. KDE untested on a real Plasma desktop. |

## Version 1.12.0 local verification (2026-12-07)

| Check | Result |
| --- | --- |
| `git diff --check`, `cargo fmt --check` (root and `voice/`) | Passed. |
| `cargo clippy --profile ci-test --all-targets --locked -- -D warnings` and `voice/` clippy | Passed, zero warnings. |
| `cargo test --profile ci-test --locked` | 1,395 passed, 0 failed, 14 ignored. |
| `cargo test --profile ci-test -p streamerz-frontend --features test-support --locked` | 184 passed, 0 failed. |
| `cargo test --manifest-path voice/Cargo.toml --locked` | 5 passed, 0 failed. |
| `cargo xwin check --locked --features dev-ui --target x86_64-pc-windows-msvc --target-dir target/xwin` | Passed. |
| `cargo audit` (root `Cargo.lock`, after updating `serde_json` to 1.0.157) | Passed, 0 vulnerabilities (10 upstream unmaintained/yanked warnings). |
| `node --test dev/tiktok-extension.test.mjs dev/moderation-extension.test.mjs dev/stream-check.test.mjs dev/overlays-client.test.mjs dev/overlays-examples.test.mjs` and `node dev/test-subathon-overlay.cjs` | 92 passed and subathon overlay passed. |
| `python3 -P -m unittest discover -s dev -p 'test_*.py'` and `python3 -P dev/locale.py check` | 61 passed; locale check passed (`pt_BR`: 47 of 3,087 unchanged streaming terms/proper nouns, 0 missing source keys). |
| `actionlint`, `python3 -P dev/package-extensions.py`, `python3 -P dev/scan_secrets.py` (staged) and full `HEAD` history secret scan | Passed (`HEAD` history: 0 findings; `--history` across `--all` local refs flags only unmerged local `refactor/p3*` branches in `src/agents.rs`). |
| `env -u WAYLAND_DISPLAY DISPLAY=:99 python3 -P dev/ui-smoke.py target/fast/Streamerz` (`en_US` and `pt_BR`) | Passed in both; hidden dev-ui backend RSS 9,340 KiB, idle CPU 0.00%. Chat emote modifiers, overlays, cheermotes and top-aligned names verified on `DISPLAY=:99` at 560x700 and 1200x800. |
| `python3 -P dev/theme-check.py` (X11 and Wayland) | Passed on both; idle renderer 0.0 wakeups/s and 0.00% CPU. |
| `cargo build --release --locked` and `LC_ALL=C target/release/Streamerz --scenario tests/scenarios` | 192 of 192 scenarios passed (running under `LC_NUMERIC=pt_BR.UTF-8` localized `0.3` to `0,3` in the Play Sound scenario). |
| `sh dev/appimage.sh dev`, `dev/packages.sh dev`, and package content checks | Built `Streamerz-linux-x86_64`, `.AppImage` + `.zsync`, `.deb`, `.rpm`, `.pkg.tar.zst` and `streamerz-flatpak-repo.tar`. Verified AppImage, `.zsync`, standalone `cmp`, `.pkg.tar.zst` (`tar --zstd`), `flatpak repo`, and `.deb`/`.rpm` entries via `ar`/`tar` and `bsdtar`. |
| Hidden release binary memory and CPU (isolated config, disconnected, 10 s after 8 s settle) | RSS 6,568 KiB, PSS 1,997 KiB, idle CPU 0.20% (2 ticks). |

Not run / unavailable locally: native `dpkg-deb` and `rpm` commands (not installed on Arch Linux; archive contents were verified with `ar`/`tar` and `bsdtar` instead), hidden RSS and idle CPU with live Twitch and OBS connected, live signed-in Twitch and YouTube moderator sessions, Windows runtime execution and Windows smoke, GPG/Ed25519/Authenticode release signing, extension store publishing, and GitHub Actions PR-to-main artifact reuse.

### Final 1.12.0 verification (2026-12-08)

Ran `LC_ALL=C python3 -P dev/check.py --release --windows` on the final code. The shared check's only
failure was the history scan across all local refs. It found 22 home-path references in unrelated
local history. The same scan passed with zero findings in a checkout containing the release branch
and its full ancestry. The staged scan and commitlint also passed.

| Check | Result |
| --- | --- |
| Formatting, Clippy and Rust tests | Passed. Backend 1,427 passed and 14 ignored, frontend 186 passed, voice 5 passed. |
| Scripts, locales, security audit and workflows | 97 Node tests, subathon overlay and 61 Python tests passed. Locale check and `actionlint` 1.7.7 passed. `cargo audit` found zero vulnerabilities and 10 allowed warnings. |
| Windows cross-check | `cargo xwin check --locked --target x86_64-pc-windows-msvc --target-dir target/xwin` passed. |
| Desktop smoke | Built the `fast` profile with `dev-ui`. `dev/ui-smoke.py` passed on `DISPLAY=:99` in English and passed Portuguese layout checks at 540 and 1100 px. The hidden development backend used 8,856 KiB RSS and 0.00% idle CPU. |
| Linux release and extensions | The shared check and the `STREAMERZ_VERSION=v1.12.0` build each passed all 192 scenarios. Built the AppImage, standalone, Debian, RPM, Arch and Flatpak repository outputs and ran `dev/check-packages.sh` with Ubuntu's `dpkg-deb` and `rpm` in a container. Linux Streamerz-Voice and all three extension zips built. |
| Hidden production binaries | Published 1.11.0 used 6,356 KiB RSS, 2,322 KiB PSS and 0.00% idle CPU. The `STREAMERZ_VERSION=v1.12.0` build used 5,296 KiB RSS, 1,061 KiB PSS and 0.10% idle CPU. Both ran on `DISPLAY=:99` with isolated settings and no live connections, sampled over 10 seconds after an 8-second settle. |

Native Windows runtime, live moderation sessions, hidden performance with Twitch and OBS connected,
release signing, store publishing and GitHub Actions artifact reuse were outside this local run.

## Version 1.13.0 local verification

Linux, 2026-12-08. The Stream page tests exercised creation from an empty broadcast list, linking a
reusable stream key, rejecting an inactive encoder and starting a broadcast through the WebSocket
forms used by the app and MCP. They used a simulated YouTube API.

| Check | Result |
| --- | --- |
| `cargo test --profile ci-test --locked` | 1,428 passed and 14 ignored. |
| `cargo test --profile ci-test -p streamerz-frontend --features test-support --locked` | 187 passed after correcting the new dialog fixture and rerunning the compiled suite. |
| `cargo clippy --all-targets --locked -- -D warnings` | Passed. |
| `cargo xwin check --locked --features dev-ui --target x86_64-pc-windows-msvc --target-dir target/xwin` | Passed. |
| `cargo build --profile fast --features dev-ui --locked` and `DISPLAY=:99 python3 -P dev/ui-smoke.py` | Passed on Linux. The smoke fixture's hidden backend used 9,280 KiB RSS and 0.00% idle CPU with its isolated settings. |
| `dev/ui-shot.py` and `dev/ui-chat.py` on `DISPLAY=:99` | Captured the TikTok account dialog at 640 and 1700 px, and the YouTube form and emote sizes at 540 and 1100 px. The TikTok card spans the dialog and the full WebSocket address is visible. |
| `DISPLAY=:99 python3 -P dev/ui-smoke.py --layout-only --locale pt_BR --page Stream` | Passed at 540 and 1100 px. |
| `LC_ALL=C target/fast/Streamerz --scenario tests/scenarios` | Passed all 192 scenarios. |
| Voice, Node and Python suites, locales, `actionlint` and extension packaging | Passed. Five voice tests, 98 Node tests and 61 Python tests passed. |
| `cargo audit` | Passed with ten allowed warnings. |
| `python3 -P dev/scan_secrets.py` and `python3 -P dev/scan_secrets.py --history` | Passed. The history scan initially flagged stale local checkpoints. After archiving them and removing the local refs, it reported nine reviewed legacy occurrences. |

Real YouTube broadcast creation and live moderation, hidden performance with Twitch and OBS connected,
Windows runtime, release packaging and signing, store publishing and GitHub artifact reuse remain open.

Final checks, after aligning the sidebar's fold button and shield with the page icons:
`python3 -P dev/check.py --windows` passed (1,428 backend and 188 frontend tests, all scenarios, Node,
Python, locales, audit, both secret scans and the Windows type-check); its `actionlint` step needed the
local copy on PATH and then passed. `dev/ui-smoke.py` passed in English and in `pt_BR`.

Hidden, isolated settings, nothing connected, second start, three runs each: the published 1.12.0 used
13.6 to 13.7 MB RSS and 0 CPU ticks in 60 seconds. A local versioned 1.13.0 build used 14.1 to 14.3 MB
and 0 ticks. The difference is not Streamerz: the local build links the system's OpenSSL 4 instead of
the OpenSSL 3 the release build uses (about 56 KiB more heap, plus larger mapped libraries), and its PSS
was lower (6.5 against 7.5 MB).

## Version 1.15.0 selective setup backups (2026-12-13)

- `env -u WAYLAND_DISPLAY DISPLAY=:99 cargo test --workspace` passed with 1,583 backend
  and 101 frontend tests. The default suite skipped 15 tests. The web integration suite ran the
  setup transfer test separately.
- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` and
  `python3 -P dev/locale.py check` passed.
- `cargo xwin check --features dev-ui --target x86_64-pc-windows-msvc --target-dir target/xwin`
  passed. This checks compilation only.
- `cargo build --profile fast --features dev-ui` and
  `env -u WAYLAND_DISPLAY DISPLAY=:99 python3 -P dev/mcp_smoke.py target/fast/Streamerz`
  passed for 114 tools. With OBS running, the app refused to restore OBS files.
- Checked the Backups page and category chooser with `env -u WAYLAND_DISPLAY DISPLAY=:99`
  and `python3 -P dev/ui-shot.py` at 1320x910 in English and 760x780 in Brazilian Portuguese.
  Used a test OBS folder and checked all eight categories and their estimated sizes.
  Unchecked Actions and commands, pressed Enter and confirmed the new backup appeared in the list.
- In streamerz-web, `npm run check` passed, including 59 PostgreSQL checks, the Worker dry run,
  local Supabase and Mailpit, and browser tests. A stalled upload that fills the account can be
  reclaimed on the next quota request after a day, even if there is no snapshot to delete.
- To exercise both repositories, build the Rust tests with `cargo test --bin Streamerz --no-run`.
  Set `STREAMERZ_SETUP_TEST` to the absolute path of the test executable Cargo reports. In
  streamerz-web, with local Supabase running, run `npm run test:integration`. The test passes a
  disposable desktop session to the Rust client over stdin and uses a local Worker with simulated R2.
  The first upload sent encrypted parts and the second sent none. A wrong passphrase left no local
  snapshot. A second folder recovered the test scenes, media and secrets with the right passphrase.
  Deleting both snapshots returned the account to zero bytes used.

This pass did not exercise hosted storage, the signed-in desktop dialogs against production, real
payments, Windows runtime, cross-distribution recovery, release packaging, signing, store publishing,
GitHub workflows or the version's idle memory and CPU measurements.


## Kick individual follows (2026-12-13)

The local web integration uses real Supabase sessions and the Worker runtime, with Kick simulated. It checks 16 individual signed events, duplicate suppression, an invalid signature and reconnect replay. Kick production delivery, hosted deployment and the signed-in desktop journey remain to be verified. Public Pusher observation on YoDa and other live channels showed follower totals rising while no follow messages arrived.

On December 13, 2026, an isolated dev build on DISPLAY=:99 watched xQc with one
enabled Kick Follow action and no steps. From 21:42:45 to 22:13:45 UTC, all 32
one-minute samples showed a connection and zero History entries. Followers went
from 1,983,709 to 1,984,200 (+491 net). A separate public socket from 21:41:57
to 22:12:57 UTC received 5,356 chat messages, one subscription and no follows.
An injected follow in a separate control instance produced one History entry.

The hosted route was tested locally with simulated Kick signatures. Set
`STREAMERZ_KICK_TEST` to the absolute Rust test binary reported by `cargo test kick::`
and run `npm run test:integration` in streamerz-web. All 16 named test followers
reached the desktop History through the local Worker and authenticated WebSocket.
The Kick suite passed 32 tests with that integration test skipped by default.
Formatting, Clippy with warnings denied, locale validation and wide and narrow
Kick settings screenshots passed. No production webhook was available for this run.

### Follow session renewal

An accelerated local test shortened the relay alarm to two seconds and renewed
sockets after 3.5 seconds. Before the fix, History recorded 20 of 60 simulated
follows. After the fix, all 60 matched by message ID, broadcaster ID, follower ID
and username across three renewals. One extra delivery produced no duplicate.
A separate burst of 491 simulated follows also matched exactly.

`cargo test kick::` passed 33 tests. The separate Worker test passed with
`STREAMERZ_KICK_TEST` set as above and `npm run test:integration`. The web
repository's `npm run check`, `cargo fmt --check` and
`cargo clippy --all-targets -- -D warnings` passed in their respective projects.
The staging credentials could list subscriptions on Kick. These checks did
not establish live follow delivery.

### Live Kick webhook (2026-12-13)

The existing Kick app used a temporary HTTPS callback. An unpromoted Cloudflare
version handled the app credentials and subscription requests. Kick's signed
deliveries went through a local Worker and Durable Object, a local Supabase
session and the Rust desktop listener with a single Follow action. No chat
messages or follows were sent. This exercised staging, not the deployed website.

From 22:59:48 to 23:30:48 UTC, xQc stayed live across 32 samples. The public
total rose from 1,984,806 to 1,985,231 (+425 net). All 492 distinct signed
events received during the 31 minutes matched exactly one action in History
by message ID, broadcaster ID, follower ID and username. There were no extra
runs. The desktop renewed at 23:14:49 and 23:29:52 UTC. One more event matched
during shutdown, giving 493 of 493 through cleanup.

The temporary tunnel logged one idle connection failure at 23:09:21 UTC.
Two requests succeeded in that second. The failed request had no observable
message ID, so retry and upstream completeness remain unverified. Public net
growth cannot measure individual delivery. A second run on YoDa was stopped
when the tunnel went offline and has no result. Kick listed zero subscriptions
before and after testing. The production Cloudflare deployment stayed unchanged.


### Streamlabs and Kick sources (2026-12-14 UTC)

The Streamlabs socket for a linked Kick account received two first follows about
1.3 seconds after each appeared in Kick's history. Both included the follower's
Kick user ID and name. One person unfollowed and followed again about 20 seconds
later. That re-follow appeared in Kick's history and was absent from Streamlabs.
The widget test was marked `isTest`. This sampled the live provider before the
desktop changes. It cannot establish a delivery rate for the integrated build.

Automatic combines eligible feeds. Streamlabs supplies no broadcaster ID, so
the Kick account merged in Streamlabs must be the same channel. A saved Kick
login for a different channel prevents delivery. Without a Kick login, only
explicit Streamlabs accepts those messages. The status confirms the socket
connection. It cannot verify the merge. Different feeds are paired once per
follower and broadcaster within 120 seconds, up to 5,000 recent deliveries.
Distinct IDs from the same feed still count. Two separate follows seen only by
different providers in that window can look like a duplicate.

For a live check, use an enabled Kick Follow action without outgoing steps.
Compare History with Kick's activity feed by user ID and time. Check a second
account, a quick re-follow and a Streamlabs widget test separately. A test
action can run real sub-actions, so inspect `isTest` before acting on it.

## Version 1.15.0 release checks (2026-12-14)

Tested in an isolated checkout to keep unrelated Twitch and chat log edits out of the release.

- `cargo test --bin Streamerz kick_` passed 47 tests. A viewer sent `!commands`
  to the real command engine with 100 additional commands. Its simulated Kick connection
  received three messages, each at most 500 characters. Joining them reproduced the
  full list in order. Tests also covered Unicode, reply IDs and a rejected second part.
  The original HTTP 400 was not reproduced in live chat.
- `cargo test --bin Streamerz` passed 1,606 tests with 16 ignored.
- `cargo fmt --check` and `cargo clippy --all-targets --locked -- -D warnings` passed.
- `cargo build --release --locked` in `voice` passed.
- In Streamerz Web, `npm run test:integration` passed with `STREAMERZ_KICK_TEST`
  and `STREAMERZ_SETUP_TEST` set to the Rust test binary. The local Worker and
  Supabase exercised signed test follows and setup backups. Production advertises
  both hosted features as disabled. Local backups remain available.
- `python3 -P dev/check.py --windows` passed on the final code, including 1,606 core,
  197 frontend and 5 voice tests, locale checks, extension and overlay tests, secret
  scans, actionlint, extension packaging and the Windows MSVC cross-check.
  `cargo audit` reported 13 allowed warnings.
- `cargo build --profile fast --features dev-ui --locked` passed.
  On Xvfb display 99 with WAYLAND_DISPLAY unset, `python3 -P dev/ui-smoke.py`
  passed in English and with `--locale pt_BR`. Checked the Backups page at both
  widths. `python3 -P dev/mcp_smoke.py target/fast/Streamerz` passed all 115 tools.
- Ran the release steps separately with `STREAMERZ_VERSION=1.15.0 cargo build --release --locked`.
  `target/release/Streamerz --scenario tests/scenarios` passed all 192 scenarios.
  `sh dev/appimage.sh v1.15.0`, copying the AppImage and zsync file into dist,
  `dev/packages.sh v1.15.0` and `bash dev/check-packages.sh` passed. Checked the
  standalone binary, AppImage, Debian, RPM, Arch and Flatpak repository. The package
  inspectors ran in a network-disabled Ubuntu 24.04 container with a temporary RPM database.

On Linux with the window hidden, a read-only Twitch channel and an isolated OBS
instance connected, sampled RSS every ten seconds for one minute after 24 seconds
of warmup. The published 1.14.0 used 12,904 to 12,944 KiB. The 1.15.0 build used
15,836 to 16,128 KiB with packaging finished. Both measured 0.00% idle CPU.
A separate 1.15.0 run overlapping packaging reached 26,248 KiB at 0.00% CPU.
Excluded a development-mode run that did not establish the two connections.

Native Windows execution, signing, extension store checks, GitHub artifact reuse,
publication and signed repository updates were not tested locally.

### Windows restore follow-up (2026-12-14)

Windows CI on aaf48721 proposed a second scene collection for an unchanged setup.
The restore preview now compares Windows drive and network paths with consistent
separators for known media references. The original two failing tests are unchanged.

- `cargo test --bin Streamerz obs_setup::restore` passed all six tests on Linux,
  including mixed separators, a network share, a Unix path and a file URL.
- `cargo fmt --check`, `cargo clippy --all-targets --locked -- -D warnings` and
  `python3 -P dev/check.py --windows` passed. The run included 1,607 core tests
  (16 ignored), 197 frontend tests, five voice tests and Windows type-checking.
- Repeated the versioned Linux build, scenario and packaging commands above.
  All 192 scenarios passed and the package contents passed validation.
  Native Windows execution and signing remain CI-only checks.

### Stream titles and alert connections (2026-12-14)

- Two public TikTok room lookups returned three U+FFFD characters in the source title.
  Tested the display suggestion with matching, conflicting and stale titles. Editing
  still uses the platform value. A mock socket that kept sending traffic without
  authenticating timed out. A second socket recovered from a disconnect automatically.
- `cargo test --bin Streamerz` and `python3 -P dev/check.py --windows` passed
  (1,610 core tests, 16 ignored, 197 frontend tests and 5 voice tests).
  `cargo fmt --check` and `cargo clippy --all-targets --locked -- -D warnings` passed.
- `cargo build --profile fast --features dev-ui --locked` and `python3 -P dev/ui-shot.py`
  on display 99 covered the Stream and Integrations pages at 620 and 1280 pixels.
  Checked both local token dialogs and the private app callback. The English smoke
  needed its old Settings selectors updated for Set up. The rerun of
  `python3 -P dev/ui-smoke.py` and the `--locale pt_BR` run passed.
  `python3 -P dev/mcp_smoke.py target/fast/Streamerz` passed all 115 tools.
- Repeated the versioned Linux build and packaging commands above. All 192 scenarios
  and package checks passed. The same 60-second hidden test with Twitch and OBS
  connected measured 16,020 to 16,248 KiB RSS and 0.00% idle CPU.
- Streamerz Web passed `node --test tests/oauth-helpers.test.mjs` (18 tests).
  Local code exchange and refresh used a simulated upstream. No live OAuth grant
  was tested. Both public helpers remain disabled. Native Windows execution,
  artifact reuse, signing and store publication require the release workflows.

### Faster builds and tests (2026-12-14)

Measured on 12 cores shared with other builds (load 5 to 25), so cold numbers are rough; the
edit loops repeat within a few seconds. An edit is a comment added to `src/core/stream.rs`.

| Step | Before | After |
| --- | --- | --- |
| `cargo check --bin Streamerz` after an edit | 7.3 s | 3.8 to 5.7 s |
| `cargo build --profile fast` after an edit | 33.6 s | 18.3 to 25.6 s |
| `cargo test --profile ci-test --no-run` after an edit | 5 min 53 s | 23.8 to 25.9 s |
| Running the unit tests | 75.0 s | 33.6 s |
| Cold `cargo check` / fast build / test build | 8 min 26 s / 14 min / 15 min 19 s | dependencies unchanged |

- The test build is incremental locally (CI keeps `CARGO_INCREMENTAL=0`). The two leaf crates alone
  took the non-incremental test build after an edit from 353 s to 247 s.
- `scenario::tests::scenarios` ran the 23 files one after another for 41 s, holding the test lock
  everyone else waited on. Each file now runs in a process of its own, all at once (8.6 s).
- `fmt::locale()` keeps tests in en-US with `cfg!(test)`, which is off for a dependency: the program's
  tests turn on `streamerz-common`'s `test-support` (a dev-dependency feature, off in normal builds),
  and a test checks it.
- Linux debug info stays in `.dwo` files: the fast binary went from 564 MB to 315 MB and the linker
  from 9 s to a fraction of that. Backtraces still show files and lines.
- Release builds with the same flags and `STREAMERZ_VERSION=v1.15.0`: 38,201,296 bytes before and
  38,221,368 after (+0.05%, cross-crate inlining). Hidden, no integrations, isolated config, second
  start: 13.89 to 14.01 MB RSS before and 13.87 to 13.91 MB after, 0 CPU ticks in 30 s for both.
  The published v1.15.0 (linked by mold in CI) measured 13.5 to 13.6 MB the same way.
- Passed: `cargo fmt --all --check`, `cargo test --profile ci-test --workspace --exclude
  streamerz-frontend --locked` (1,566 + 39 + 10 tests, with a decimal comma locale), `cargo test --profile ci-test -p
  streamerz-frontend --features test-support --locked` (199), `cargo clippy --profile ci-test
  --workspace --all-targets --locked -- -D warnings`, `cargo build --release --locked` with all 192
  scenarios, `cargo xwin check --locked --target x86_64-pc-windows-msvc --target-dir target/xwin`,
  actionlint, and the release workflow and check script unit tests.
- Not tested here: CI itself (it runs when the version's pull request is pushed), native Windows
  tests (the leaf crates' Windows-only tests now run there with `--lib`), and mold or sccache through
  `dev/build-env.sh`, as neither is installed on this machine.

### Version 1.16.0 local verification (2026-12-15)

- Formatting, lint and unit tests (verified on `release/1.16.0`):
  - `cargo fmt --all --check`: passed.
  - `cargo clippy --profile ci-test --workspace --all-targets --locked -- -D warnings`: passed.
  - `cargo test --profile ci-test --workspace --exclude streamerz-frontend --locked`: 1,667 core tests passed (17 ignored), 45 `streamerz-common` passed, 10 `streamerz-schema` passed (0 failed).
  - `cargo test --profile ci-test -p streamerz-frontend --features test-support --locked`: 212 passed, 0 failed.
  - `cargo xwin check --locked --features dev-ui --target x86_64-pc-windows-msvc --target-dir target/xwin`: passed.
- Scripts, contracts, locales and secrets:
  - `python3 -P dev/locale.py check`: passed (4,584 keys).
  - `python3 -P dev/verify-contracts.py --strict`: 3/3 passed (`extension-protocol`, `kick-vps-relay`, `studio-format1`).
  - `python3 -P dev/sync-extension.py --strict-missing`: passed against `streamerz-extension`.
  - `python3 -P dev/test-suite.py --suite js,python,contracts,obs`: 172/172 passed in 3.29 s (75 JS, 87 Python, 3 contracts, 7 OBS).
  - `node dev/test-subathon-overlay.cjs`: passed.
  - `python3 -P dev/package-extensions.py`: built Chrome (50.1 KB), Edge (50.1 KB) and Firefox (49.2 KB) packages.
  - `python3 -P dev/scan_secrets.py`: no secrets in staged changes; history scan of `release/1.16.0` had 0 findings (local findings existed only on unpushed temporary `t3/*` worktree branches).
  - Conventional commit check: all commits on `origin/main..HEAD` and `streamerz-web` `main..HEAD` matched single-line `<= 72` char rules.
- Hidden-display UI and MCP smokes (`cargo build --profile fast --features dev-ui --locked`, Xvfb 1920x1080):
  - `dev/ui-smoke.py target/fast/Streamerz` (English, including `Ctrl+K` Command Palette, floating Ask AI bubble and 3-tab MCP page): passed; post-hide RSS 9,260 KiB, idle CPU 0.00%.
  - `dev/ui-smoke.py target/fast/Streamerz --locale pt_BR`: passed with zero horizontal overflow.
  - `dev/mcp_smoke.py target/fast/Streamerz`: passed all 124 MCP tools.
  - `dev/mcp_smoke.py target/fast/Streamerz --setup-only`: passed.
  - Hidden-display screenshot pass across 19 v1.16.0 states (OBS Studio 1280 px and 620 px, Live Manager, Plugin Doctor, Cutout Wizard Steps 1 to 3, AI & MCP all 3 tabs, floating Ask AI bubble chat, Command Palette, Overlay Generator Steps 1 to 2, Overlay Code tab, Donations and Kick VPS relay): 19/19 passed with `overflow=[]`.
- Release build, conformance scenarios and hidden budget (`STREAMERZ_VERSION=1.16.0 cargo build --release --locked`):
  - Release binary size: `40,408,320` bytes (38.54 MiB) vs `38,221,368` bytes on v1.15.0 (+5.72%).
  - `LC_ALL=C target/release/Streamerz --scenario tests/scenarios`: 193 of 193 scenarios passed. Running without `LC_ALL=C` on a `LC_NUMERIC=pt_BR.UTF-8` host formats `0.3` as `0,3` in the `Play Sound` log assertion, matching OS locale formatting behavior.
  - Hidden release measurements (`--hidden`, `setup_completed: true`, isolated config, 24 s warmup, 30 s sample at 5 s intervals, 2 runs each):

| Scenario | RSS (KiB) | PSS (MiB) | USS (MiB) | Threads | Idle CPU (30 s) |
| --- | --- | --- | --- | --- | --- |
| Clean hidden (`--hidden`, no integrations) | 6,848 to 6,992 (6.69 to 6.83 MiB) | 2.20 to 2.25 | 2.06 to 2.07 | 2 | 0 ticks (0.00%) |
| Hidden + live `dev/fake_obs.py --plugins all` connected | 17,204 to 17,388 (16.80 to 16.98 MiB) | 12.09 to 12.21 | 11.81 to 11.92 | 2 | 0 ticks (0.00%) |

- Companion repositories:
  - `streamerz-web` (`feat/release-1.16`, `2f94b64`): unit/copy/icon/VPS-relay tests, Astro build (425 pages), Playwright 375 px + 1280 px (`21/21` site + `7/7` studio), `legacy-scan` (0 findings), Wrangler dry-run, real Postgres 17 pgTAP (66/66), `supabase:check`, integration and Mailpit E2E (`3/3`) passed.
  - `streamerz-extension` (`main`, `d4ce346`): `npm run check` passed (lint clean, 4 store ZIPs built, 103/103 tests passed, Chromium and Firefox smoke tested).
- Unavailable or not tested locally:
  - `actionlint` and `cargo-audit` were not installed on PATH.
  - Live OBS Studio with real third-party plugins, live Twitch/Kick/YouTube/TikTok/Streamlabs/StreamElements accounts, real Kick webhook deliveries, native Windows execution, Linux distro packaging for 1.16.0, release signing, and GitHub Actions CI or extension store publication.

### Stream Studio local verification (2026-12-17)

- Built on Linux with `cargo build --profile fast --features dev-ui`. Ran `cargo fmt --check` and `cargo clippy --all-targets -- -D warnings` for the root and frontend manifests. Both passed.
- `cargo test --manifest-path frontend/Cargo.toml --features test-support` passed 220 tests. `python3 -P dev/locale.py check` passed. `python3 -P -m unittest discover -s dev -p test_fake_obs.py` passed eight tests, including cross-canvas reuse by UUID.
- On the hidden display, `env -u WAYLAND_DISPLAY DISPLAY=:99 python3 -P dev/ui-smoke.py target/fast/Streamerz --page Stream --layout-only` passed in English and with `--locale pt_BR`. The filter dialog created a black and white filter against the simulator. `env -u WAYLAND_DISPLAY DISPLAY=:99 python3 -P dev/mcp_smoke.py target/fast/Streamerz` passed 124 tools. Restore correctly stopped because OBS was running.
- OBS 33.0.3 with Aitum Vertical, two pairs of new off-air scenes using still images. Inspected both canvases via the core API and compared the drawn view to OBS screenshots. The League pair at 1280x800 and Minecraft pair at 800x680 had no horizontal overflow. Both program scenes stayed unchanged. No streaming, recording or live game capture.
- In the website repository, `STREAMERZ_DOCS_DIR=../streamerz npm run check` passed, including 30 browser tests, the Worker dry run and local Supabase and Mailpit suites. No production webhook, DNS, deployment, signing or release checks in this pass.
- `cargo test --bin Streamerz` passed 1,692 tests, with 17 ignored. `python3 -P dev/scan_secrets.py` found no secrets in the staged changes.

## 1.16.0 local Stream Studio checks, 2026-12-17

Test with a private OBS collection and private Streamerz settings on Xvfb. Only use the
user's collection for the agreed off-air test scenes, reads and inspection. Check that both
program IDs stay unchanged during inspection. Do not start an output.

- `cargo fbuild --features dev-ui` built the Linux desktop app. The window's own
  `StreamerzUi` screenshots at 800x680, 1280x800 and 1640x980 showed both scene lists,
  both source lists and their creation buttons. The small layout stacks the pairs.
- Connected to OBS 33.0.3 with Aitum Vertical, Source Clone and Advanced Masks.
  The searchable Add to OBS picker showed the five main and five Aitum destinations.
  Studio layers offered Chat, Event alerts, Camera frame and Full layout.
- In isolated OBS, created and inspected main and portrait scenes. Edited a text source
  using Enter and verified its content. Delete asked to remove the selected item.
  Linking a main scene left both outputs alone until a program change, then Aitum followed.
  Adding an existing source reused the input UUID across canvases.
- Ran `cutout.begin`, `cutout.update`, `cutout.plan`, `cutout.apply` and `cutout.undo`
  against isolated OBS. A champion cutout used Source Clone, Crop and Advanced Masks v2.
  Undo preserved the unrelated source. Inspected the two separate off-air test scenes with
  the supplied stills. The original game inputs had no filters.
- `cmake -S plugins/obs -B target/obs -DCMAKE_BUILD_TYPE=Release -DSTREAMERZ_OBS_TEST=ON`,
  `cmake --build target/obs -j2` and, each with
  `env -u WAYLAND_DISPLAY DISPLAY=:99 LIBGL_ALWAYS_SOFTWARE=1`, `target/obs/profiler-test` and `target/obs/links-test`
  passed. The fixture reported 2.27 ms for the source and 1.13 ms for its filter.
  The desktop dialog also read a sample over OBS WebSocket. Linux OpenGL had no GPU timings.
- `node --test dev/overlays-examples.test.mjs` passed 35 tests.
- `env -u WAYLAND_DISPLAY DISPLAY=:99 python3 -P dev/mcp_smoke.py target/fast/Streamerz`
  passed all 124 tools. Backup restore was correctly refused with OBS running.
- `cargo test --locked --bin Streamerz -- --test-threads=4` passed 1,708 tests with 17 ignored.
  A previous run at default concurrency saw the parent executable in the Linux process-list
  test immediately after spawning sleep. The rerun passed without changing that test.
- `cargo test --locked -p streamerz-frontend --features test-support` passed 224 tests.
  `env -u WAYLAND_DISPLAY DISPLAY=:99 python3 -P dev/ui-smoke.py --layout-only --page Stream`
  passed for the English dark layout.
- Retested in the final desktop build. Text changes appeared in the drawn preview after saving.
  The abilities cutout applied and rolled back using the planId and receiptId from command replies.
- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`,
  `python3 -P dev/scan_secrets.py` and `git diff --cached --check` passed.
- The release stays open. This pass does not certify Windows, packaging, signing, stores,
  GitHub jobs, live broadcasting or release performance budgets.

### OBS module setup, 2026-12-18

- Built the native module with `cmake -S plugins/obs -B target/obs -DSTREAMERZ_OBS_TEST=ON -DCMAKE_BUILD_TYPE=Release`
  and `cmake --build target/obs`. Both `profiler-test` and `links-test` passed under
  `env -u WAYLAND_DISPLAY LIBGL_ALWAYS_SOFTWARE=1 xvfb-run -a`. The link test covers
  a conflicting change to an existing Aitum link.
- Built a second Linux module with `-DSTREAMERZ_OBS_SDK=ON` and the pinned headers.
  Tested both builds in a separate OBS 33.0.3 profile with obs-websocket 5.7.6.
  Verified cancellation, first install while OBS was running, a same-protocol upgrade,
  backups, restart advice, build verification after reconnect and source measurements.
  With Aitum Vertical 1.6.7, saved a Streamerz link in OBS, checked the saved canvas entry
  and confirmed it was still native after restarting the test instance. No output started.
  The OBS doctor reported zero blockers. Both fixture outputs lacked platform assignments.
- Verified the older profiler migration offline. The backup matched its original SHA-256
  and the new binary matched the embedded module. A second request made no changes.
- `cargo fbuild --features dev-ui` passed. Inspected the Stream window with the dev UI
  on display :99 at 1370x900 and 760x650. The loaded module reported Ready with no restart
  instruction. `env -u WAYLAND_DISPLAY DISPLAY=:99 python3 -P dev/ui-smoke.py --layout-only --page Stream`
  passed the English dark layout checks.
- `cargo test --locked --bin Streamerz -- --test-threads=4` passed 1,727 tests with 17 ignored.
  An earlier run used catalogs compiled before the last locale edits. Both affected tests
  passed after the rebuild. `cargo fmt --check`, `cargo clippy --all-targets --locked -- -D warnings`,
  `python3 -P dev/scan_secrets.py` and `git diff --cached --check` passed.
- `cargo test --locked -p streamerz-frontend --features test-support` passed 229 tests.
  `env -u WAYLAND_DISPLAY DISPLAY=:99 python3 -P dev/mcp_smoke.py target/fast/Streamerz`
  passed all 124 tools including offline module discovery. Backup restore was refused
  while the test OBS was running.
- `python3 -P dev/locale.py check` passed and reported 89 unchanged English strings in
  Portuguese. `actionlint .github/workflows/build.yml` passed.
- Cross-compiled and linked a Windows x64 DLL with clang-cl, llvm-lib and lld-link using
  the pinned headers, cached Windows SDK and a test-only declaration of the MSVC
  intrinsic `_udiv128` missing in Clang. Verified the OBS entry points. Native Windows
  builds, loading, installation permissions, signing, distribution packages, GitHub jobs
  and broadcasts were not tested. Version 1.16 stays open.

### Builds without optimization (2026-12-22)

The main crate alone took about 1,700 s of processor time at `opt-level = 1`. The `fast` and `ci-test` profiles now
leave our own crates at 0 and keep the dependencies at 2. Measured on 12 cores with other work running, so
the numbers are rough.

| Step | Before | After |
| --- | --- | --- |
| Our crates, test build from nothing | 395 s | 163 s |
| Our crates, `fast` build from nothing | not measured alone | 107 s |
| `fast` build after a one-line edit | not measured again | 28 s |
| Test build after an edit | not measured again | 42 s |
| Running the core tests | 53 s | 53 s |

- Don't measure CPU or memory with these builds: only a release build counts.
- A test program run by hand needs `RUST_MIN_STACK=8388608`. Cargo sets it from `.cargo/config.toml`.
- `sccache` helps with the dependencies: a second folder, worktree or a clean takes them from the cache.
  Our own crates are incremental, which it can't keep. Set `rustc-wrapper` in `~/.cargo/config.toml`, never in
  the repository.
- An editor or assistant that runs `cargo check` on save needs its own target folder, or it makes every build wait.

### Ask AI (2026-12-22)

- Core 1,793 tests, window 246, the other crates 56, clippy with warnings as errors, and the Windows type check.
- `dev/ui-smoke.py` in English and Portuguese, and the light layout. It asks a pretend agent
  (`dev/pretend-agent.py`, the real broker and tools, no provider) for a command: another client can't allow
  it, Allow runs it, and with Full access a command is made and deleted with no question.
- `dev/mcp_smoke.py`: 127 tools. `dev/test-examples.mjs`: every check passed, with the new sounds.
- Real agents, one short question that uses a tool, then a second one in the same chat:

| Agent | First text | Whole answer | Second answer |
| --- | --- | --- | --- |
| Claude Haiku | 5.0 s | 5.9 s | 2.4 s |
| Codex, GPT-5.6-Luna, low | 9.9 s | 10.9 s | 3.1 s |

- Tokens at the start of a Claude chat: 109,216 before, 20,352 after.
- Not tested: OpenCode and Gemini answering for real, and the sounds on Windows and macOS.

### Recovery

- `python3 -P dev/crash.py target/release/Streamerz` crashes a release build in its own folder and checks that it comes
  back hidden with OBS connected, stays closed after too many crashes, and stays closed when asked to quit.
- `dev/pretend-agent.py` fails on purpose when the request says `drop`, `limit`, `stuck` or `die`. Everything about
  Ask AI's recovery can be tried with it, with no provider and no cost.
- `core/boundary.rs` fails when code connects, listens, watches or writes a file without the shared parts that recover.

### Overlays that look made by a person (2026-12-24)

- `node dev/test-examples.mjs` takes `PART=sets` or `PART=widgets`, so two private instances can do both halves at once
  (`STREAMERZ_TEST_WS`, `STREAMERZ_TEST_HTTP`). 1,255 checks: 833 for the seven sets, both shapes, and 422 for the rest.
  Every set is checked to follow My look and to use only fonts that come with Streamerz.
- `node dev/styles.mjs` photographs the generator's six styles, and draws the pictures of its list with `--list`.
- `dev/fonts.py` makes the fonts again from Google Fonts at one commit. A test compares its list with the program's.
- `overlay_art` was tried on the real sites: a search shows a numbered sheet, a print is cut out of its paper in about a
  second, and a font comes with its `@font-face`. Openverse answers only some ten searches a day for each connection, so
  every search asks the open collection of the Cleveland Museum of Art too, and says when Openverse is out.
- What each picture is, who made it and its licence are in the set's `CREDITS.txt`; the fonts' are in
  `assets/overlays/fonts/LICENSES.txt`.

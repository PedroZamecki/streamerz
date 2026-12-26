# Performance

The rule is the least RAM and CPU possible. The budget: the hidden window with Twitch and OBS connected under
25 MB RSS and about 0% CPU when idle. This page says how to measure, what was measured, what was decided, and what was
refused, so nobody has to try it twice.

## How to measure

| What | With | Notes |
|---|---|---|
| Hidden memory and idle CPU | `dev/hidden.py OLD=PROGRAM NEW=PROGRAM` | Each build alone, with a pretend OBS and with only Kick on. The table for a version's pull request |
| A start and a busy chat | `dev/busy.py OLD=PROGRAM NEW=PROGRAM` | In turns on one fast core, on disk and not in `/tmp`, which is memory |
| Chat, Community and Memory Saver in depth | `dev/memory.py --out FOLDER` | `--messages` in steps of 50, `--cases repeat unique off ttl`, `--rate`, `--seed`, `--memory-saver`, `--visit-community` |
| Where memory is asked for | `dev/memory.py --heaptrack-lib libheaptrack_preload.so` | `heaptrack_interpret` before `heaptrack_print` |
| The Stream page with OBS live, on the real graphics card | `dev/stream-cost.py --module MODULE LABEL=PROGRAM` | Private OBS |
| Overlay pages against films in OBS | `dev/test-lighter.py PROGRAM` | Private OBS |
| The window on Windows | `dev/windows-cost.py`, `dev/windows-stream.py` | Run on Windows itself |
| Memory hidden and time to come back on Windows | `dev/windows-crash.py` | Run on Windows itself |

- **Measure release builds.** A test build (`ci-test`) made a gain of 7 to 9% look like 24 to 33%.
- **Give each run its own copy of the program.** The system doesn't take back pages that two running programs share, so
  several runs of one file, or an assistant's `Streamerz --mcp` beside it, are counted for both.
- **Run the two builds in turns**, several rounds, and keep a gain only when the slowest round after beats the
  fastest before. Measure something the change doesn't touch as a control.
- **Prefer counts to times** where there is one: draws, layouts, bytes written, requests. They don't depend on what
  else the computer is doing.
- RSS counts shared libraries in full, PSS shares them out, USS is only the program's own. Compare the same one.
  Numbers taken under Heaptrack are never the program's normal memory.
- Freeing memory and giving it back to the system are two things: an old allocation can keep a page in use. That's why
  `trim_memory` is called after something large goes away. The window is a program of its own, so hiding it gives
  everything it had back.
- No accounts, real settings or real Community files in a measurement: the scripts make their own.

## The program, 1.17.0

December 2026, Linux x86_64, release builds. Measured again with the floating windows and face filters in, both unused: the
same. Memory is higher by 2 MB on a computer whose swap is full, which can't move the fixed tables out.

A start and a busy chat (`dev/busy.py`, medians; a message includes the test's own request):

| Chat | Version | Start | CPU to start | CPU a message | Slowest message | Written | Memory after | Of it its own |
|---|---|---:|---:|---:|---:|---:|---:|---:|
| New | 1.16.0 | 23 ms | 16 ms | 25 us | 4.0 ms | 0.4 MB | 24.1 MB | 3.5 MB |
| | 1.17.0 | 17 ms | 15 ms | 24 us | 1.0 ms | 0.4 MB | 23.3 MB | 3.2 MB |
| 20,000 people saved | 1.16.0 | 55 ms | 47 ms | 31 us | 4.3 ms | 0.4 MB | 30.3 MB | 9.7 MB |
| | 1.17.0 | 46 ms | 44 ms | 32 us | 1.0 ms | 0.4 MB | 28.8 MB | 8.9 MB |
| Every message runs an action, a client hears it all | 1.16.0 | 22 ms | 18 ms | 491 us | 1.8 ms | 0.3 MB | 31.9 MB | 10.5 MB |
| | 1.17.0 | 18 ms | 19 ms | 218 us | 2.6 ms | 0.3 MB | 25.2 MB | 4.8 MB |

Hidden (`dev/hidden.py`):

| With | 1.16.0 | 1.17.0 | Of it its own | Idle CPU |
|---|---:|---:|---:|---:|
| Nothing | 6.7 MB | 6.5 MB | 0.7 MB | 0.00% |
| OBS | 13.5 MB | 13.2 MB | 2.6 MB | 0.00% |
| Only Kick on | 6.6 MB | 6.7 MB | 0.7 MB | 0.00% |

The program file went from 46.8 to 42.8 MB. 1.16.0 had already taken a new chat's message from 44 to 22 us and a start with
20,000 people from 113 to 50 ms (from 1.15.0).

On Windows 11, a laptop with a Ryzen 5 5500U, a pretend OBS connected (1.17.0): 4.3 MB of its own, under 1 MB in use once
hidden, and no processor time at rest. After a crash it is back in 0.4 s and has OBS again after 1.3 s. The program file went
from 35.1 to 32.7 MB. The chat page at 20 messages a second with emotes takes 5.5 to 8.4% of one core (8.4 to 10.1% before).

## The window, 1.16.0

The window process takes 53 to 54 MB (39 MB PSS) and 0% with nothing moving, on the real graphics card. Percent of
one core, before and after 1.16's work:

| What is open | Window before | Window after | GPU before | GPU after |
|---|---:|---:|---:|---:|
| Chat, 12 messages with moving emotes | 43.8% | 2.8% | 20.7% | 0% |
| Chat, 20 messages a second with emotes | 44.2% | 12.2% | 10.0% | 2.1% |
| Chat, 5 messages a second with emotes, Hyprland | 62.3% | 11.0% | 19.9% | 2.4% |
| Stream page, two moving canvases with sound, OBS module | 53 to 64% | 1.0% | | 0% |
| Ask AI, an answer 25 seconds in | 37% | 18.5% | | |
| Settings, nothing moving | 0.7% | 0% | | |
| Windows: chat, 12 messages with moving emotes | 27 to 32% | 3.4 to 3.6% | 6.1 to 6.4% | 4.9 to 5.1% |
| Windows: chat, 20 messages a second with emotes | 41 to 42% | 9.6 to 11.7% | 6.1 to 6.5% | 5.1 to 5.2% |

- The Stream page and Ask AI rows join two rounds of work, measured on different days with slightly different scenes.
- **An image that moves by itself never makes the window draw** (an emote, the ring of the Ask AI button, OBS's
  picture). `crates/streamerz-live` changes only its pixels: on Wayland in a small surface over the window, on X11 and
  Windows in the texture the window already has. The desktop pays a little for it: Hyprland went from 5.0 to 6.3%.
- New pictures and sound levels go straight to the layer that shows them. Levels are read from memory the OBS module
  shares.
- 1.17.0 sends the window only what changed and keeps the parts that didn't: at 20 messages a second the open chat page went from
  21.1 to 7.5% of a core and the Log from 10.9 to 5.2% (instructions: 818 to 394 and 360 to 141 million a second). With
  actions running, what goes to the window fell from 1,137 to 12 KB a second. A full chat page takes 58.2 MB instead of 74.7.
- What is left in a busy chat is the new messages themselves. An answer being written draws 12 times a second.

## Beside a live OBS

The Stream page once made OBS lag on a real stream, because a hidden Chromium drew every overlay again whenever
the module was missing. `dev/stream-cost.py` rebuilds that case: 1080p at 30 frames, full-screen animated overlays on
two canvases, recording in x264. Percent of one core:

| What is open | Program | Window | Hidden Chromium | GPU, all of Streamerz |
|---|---:|---:|---:|---:|
| Any other page | 0% | 0% | 0% | 0% |
| Stream page without the module, before | 3% | 99 to 101% | 220 to 249% | 61 to 63% |
| Stream page without the module, after | 1% | 12 to 13% | 0% | 4% |
| Overlay editor, an overlay that repaints every frame, before | 6% | 95% | 127% | 27% |
| Overlay editor, after | 3% | 46% | 59% | 20% |

- Without the module the page shows 5 OBS screenshots a second unless something else is picked.
- With the module on Linux the picture stays on the graphics card: OBS hands the texture over and nothing is copied.
- While pictures show, OBS's count of late frames is read every 3 seconds. When it falls behind they slow down, then
  pause, and the page says so.
- The overlay editor asks for pictures no larger than they are drawn, 20 a second at most, and only once the last one
  was taken.
- OBS was late with no frame in any run here, before or after: the lag itself was never reproduced, only its cause.
- On the Windows laptop the page took 7.6% with the module and 10.7% without it, where screenshots also cost the
  program 4.4% and OBS 9 more points.

## Overlay pages in OBS

What one full-screen source (1920x1080, 30 pictures a second) adds to an OBS that takes 3% of a core and 1% of the
card with nothing in it:

| Source | CPU | GPU |
|---|---:|---:|
| Page that paints a moving background, alone in OBS | 35% | 7 to 14% |
| Page that never moves | 8% | 2% |
| See-through VP9 video | 90% | |
| H.264 video, 30 pictures a second, by the graphics card | 15 to 23% | 13% |
| Streamerz film, 20 to 30 a second | 3% | 1 to 2% |
| Streamerz film, see-through | 5% | 2% |
| Picture | 1% | 0% |

- Most of a video's cost is bringing each decoded picture back from the card, copying it twice and sending it there
  again. A film for the module skips all of it. OBS's mixer draws a meter for every video, a fifth of its cost: silent
  ones are hidden from the mixer.
- A whole look with `dev/test-lighter.py` (4 pages on each of two canvases, chat left as a page): OBS went from 79 to 23%
  of a core and from 15 to 8% of the card. A real theme: 75 to 41%, the rest being a chat page that never rests.
- A film of 10 seconds takes about 25 seconds to make and 7 to 70 MB of disk.
- In a page, animate only `transform` and `opacity`: anything that moves the layout makes the browser lay the page out
  again for every frame. A page that shows nothing stops its timers and writes a text only when it changes.

## What holds memory

Every Community record is kept, with its statistics, across restarts: the user's decision. So people are the one part
that grows, and the work went into making each one small.

- **Records are packed.** A person is compact JSON in RAM, unpacked only while it changes. The list on the
  Community page gets only the columns it shows (58 MB with 25,000 people instead of 105), a card asks for the full
  record, and leaving the page or hiding the window drops the list.
- **Saving copies nothing.** The records are written straight from where they live, through a 64 KB buffer.
- **Saves add only what changed.** A due save appends the people who spoke to `community.changes`, and the whole file is
  written on quit or once the changes outgrow it. The changes name the exact file they follow, so they never go on a
  restored or older one. They aren't flushed one by one: a power cut can lose the last half minute, a crash
  nothing more than before.
- **People are found by hash**, credits by a sorted index over the names in their order.
- Matching a command copies nothing, and compiled patterns are kept (64 at most).

25,000 different people, one message each, before (1.2.0) and after the packed records:

| | Before | After |
|---|---:|---:|
| RSS after 15 s idle | 224.6 MiB | 32.0 MiB |
| Highest RSS | 266.1 MiB | 32.0 MiB |
| CPU during the traffic | 198.9 s | 2.7 s |
| Slowest 1% of the answers | 86.7 ms | 1.7 ms |

The strategies compared, in one program, 10,000 people at 1,000 messages a second:

| Strategy | RSS kept | CPU | Slowest 1% |
|---|---:|---:|---:|
| Full maps, copied to save | 102.3 MiB | 8.5 s | 35.8 ms |
| Full maps, saved in place | 64.6 MiB | 5.0 s | 13.6 ms |
| Packed, copied to save | 66.0 MiB | 7.2 s | 30.2 ms |
| **Packed, saved in place** | **29.3 MiB** | **4.0 s** | **2.7 ms** |
| Deflated, saved in place | 28.3 MiB | 9.8 s | 37.9 ms |

Writing through the small buffer instead of a whole string took 31.6 MiB instead of 41.7, for a slowest 1% of 11.2 ms
instead of 6.6 on an SSD: RAM won.

What goes away by itself, and when:

| What | Limit | Let go |
|---|---|---|
| Chat lines | 400 a platform, 1,000 in all, or the lifetime picked | The oldest first; all of them with the history off |
| Decoded pictures in the window | 48 MiB and 4,096 of those not on screen | The one drawn longest ago first; all of them when the window is hidden |
| Pictures on disk | 50 MiB in all, 8 MiB each | The oldest first |
| Action history | 100 records | The oldest first |
| User cards | 200, ten minutes | The old ones, then the oldest, when full |
| Picture downloads | Six at once, a minute each | When each is done |
| Credits | The stream | On reset, or when 12 hours old at a start |

**Memory Saver** (Settings, after a restart) loads no Community, credits, chat history, emote catalog or images, and
leaves the Community file as it is. Commands, actions and connections go on. First Words and Kick's random user keep
their people in small files on disk for the session. The same 60,000 messages from different people, with 25,000 saved:

| | Normal | Memory Saver |
|---|---:|---:|
| RSS after the traffic and 15 s idle | 61.2 MiB | 21.2 MiB |
| CPU, of one core | 46.3% | 28.0% |
| Slowest 1%, with First Words asked each time | 13.3 ms | 1.4 ms |
| Written | 9.55 GB | 0.9 MB |

The normal numbers are from before the saves added only what changed.

## Refused, and why

| Idea | Would save | Would cost |
|---|---|---|
| Deflate each Community record | 1 MiB with 10,000 people | Over twice the CPU |
| Gzip the whole Community file | 94% of the file on made-up data | Nothing in RAM, and more work at each save |
| Drop people who are gone for long | Most of what grows | The user's history: decided against |
| Save Community less often | Writes | More lost in a crash |
| Build our own code for speed (`opt-level = 3`) and not size | 14% of a busy chat's CPU | A program of 58.5 MB instead of 41.4, and 11.5 MB more memory |
| Build the drawing crates for speed | Nothing worth it | 9.5 MB. Only `streamerz-live` is: fitting an image went from 292 to 36 us |
| Leave out the unwind tables | 4.7 MB of the file, no memory | The system's crash dumps can't be read |
| Keep compiled patterns on each command | Compiling again past 64 patterns | More code when commands change |
| Send previews to the window as raw bytes, not text in JSON | About a quarter of their traffic (an estimate) | A second kind of message in the pipe. Later, if it shows in a profile |

Tried and dropped, all inside the noise: reusing the buffer that writes to the window (3.88 to 3.80 ms), reusing the one
the window reads into (14.1 to 13.6 ms), fewer copies in the Community record of a message (33.7 to 33.1 ms).

## Still open

- The budget with a real Twitch login and a real OBS, and real busy chats, were never measured. The tables use
  `dev/fake_obs.py` and made-up messages.
- The target of 1 to 2% of one core at 1,000 messages a second was not met when it was last measured (37% normal,
  28% with Memory Saver, November 2026, before the saves added only what changed).
- A ceiling of 100 MB over months isn't proven. Without a limit of their own: command counters and cooldowns, signals
  nobody waits for, queued actions, and the addresses of the pictures on disk. Found by reading in November 2026:
  check again before building on it.
- A long session that opens and works every user card with real pictures was never run.
- OBS's own process took 4 to 5 points more with one 1.16 build than before. The cause was not looked into.

## Floating chat

Run `python3 -P dev/floating.py` after `cargo build --profile fast --features dev-ui` (about 50 seconds).
It opens two windows in turn on a private headless Sway display, gives each 15 lines, then sends
short messages at each rate for six seconds. The GPUI one is only for this comparison: a transparent
layer with the same font and size, and plain words. The native one draws the real chat. The crate that
draws it is optimized in this profile too, a little less than in a release.

Intel laptop (Iris Xe), December 2026. CPU is percent of one core. Graphics is the memory its graphics
context holds, outside the process's own. The last column goes from sending a line to drawing it.

| Window | Messages a second | Memory (MiB) | Own (MiB) | Graphics (MiB) | CPU (%) | Compositor CPU (%) | GPU (ms a second) | Frames a second | To the screen (ms) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| GPUI | 0 | 61.5 | 15.4 | 44.0 | 0.00 | 0.00 | 0.0 | 0.0 | - |
| GPUI | 2 | 61.7 | 15.6 | 44.0 | 0.33 | 0.00 | 0.6 | 2.0 | 0.3 |
| GPUI | 20 | 61.7 | 15.6 | 44.0 | 3.00 | 0.67 | 5.7 | 20.0 | 0.4 |
| native | 0 | 22.5 | 7.4 | 0.0 | 0.00 | 0.00 | 0.0 | 0.0 | - |
| native | 2 | 22.6 | 7.5 | 0.0 | 0.17 | 0.17 | 0.0 | 2.0 | 1.0 |
| native | 20 | 22.6 | 7.5 | 0.0 | 2.00 | 1.17 | 0.0 | 20.0 | 1.0 |
| native, 3 moving emotes | 0 | 27.8 | 7.7 | 0.0 | 0.67 | 0.33 | 0.0 | 10.0 | - |

In the release build the native window takes 13 MiB before its first line (3.6 its own) and 25.5 MiB with ten
lines, badges and moving emotes (5.3 its own), at 0.2% CPU.

On the Windows laptop (Ryzen 5 5500U) it takes 17.1 MiB with ten lines and a moving emote (4.6 its own) at about 0.5% of
one core, and nothing with no line.

A locked chat with 15 lines at 400x480, release build, ten seconds each, old and new running at the same time:

| | Before | Now |
| --- | ---: | ---: |
| Still | 0.00% | 0.00% |
| 20 messages a second | 1.20% | 0.91% |
| A moving emote | 0.08% | 0.08% |
| Memory (MiB) | 12.4 | 12.4 |

The rest of a message is its words (4 µs each), and copying the lines that moved up. Moving the window draws nothing:
the desktop is only told its new place.

A web page (`python3 -P dev/floating-web.py --costs`), with the engine's own processes:

| | Copied as pictures (before) | On the screen by the graphics card (now) |
| --- | ---: | ---: |
| Still, Sway | 153 MB, 0.00% | 157 MB, 0.00% |
| Moving, Sway | 154 MB, 25.6% at 21 frames a second | 166 MB, 4.3 to 5.6% at the screen's own pace |
| Still, X11 | not measured | 203 MB, 0.00% |
| Moving, X11 | not measured | 5.5 to 5.8% |
| Moving, Hyprland at 125% | not measured | 7.1% |

On the Windows laptop (WebView2) a still page takes 132 MB in 7 processes and 0.00%, a moving one 7 to 13% of a core, all of
it the engine's. There a still chat takes 4 MB and 0.00%, 20 messages a second 1.6 to 2.5%.

Most of the memory is the engine's own files, shared with other programs that use it: about 66 MB is the page's.
Drawing in software saves 28 MB and costs 3 points of processor time more, so it isn't used. At 125% GTK draws the page
at twice its size, which is where the difference on Hyprland comes from.

Drawing GPUI in software (`--renderer pixman`) takes it to 170 MiB, native stays the same.

So the settings are in GPUI and the chat is a small program of its own (`crates/streamerz-floating`).
Keeping the main window alive for it would keep its graphics device, fonts and page state while the
streamer uses only chat. The small one shapes text with cosmic-text, keeps each line drawn, and gives the
desktop only the part that changed. It holds no graphics context. A line fades in six steps over
270 ms. A moving emote draws its own few pixels, 30 times a second at most. Nothing else is on a clock:
with nothing to show there is no window, so a fullscreen game goes straight to the screen again.

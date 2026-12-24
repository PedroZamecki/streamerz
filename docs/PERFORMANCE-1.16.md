# Performance pass for 1.16

December 22, 2026, Linux x86_64, 12 threads. Hot paths of a busy chat, the previews and the pipe to the window.
Earlier work is in [Memory experiments](MEMORY-EXPERIMENTS.md) and [Memory Saver](MEMORY-SAVER.md).

## The real cost, release builds

The first pass (below) measured test builds. This is 1.15.0 as published against 1.16.0 built here with the
same profile (`dev/busy.py`, 5 rounds in turns on one fast core, medians; "Before" is 1.16.0 with the first pass only):

| Chat | Build | Start | CPU to start | CPU a message | Slowest message | Written | Own memory |
|---|---|---:|---:|---:|---:|---:|---:|
| New, 4,000 messages | 1.15.0 | 21 ms | 15 ms | 44 us | 7.8 ms | 5.1 MB | 3.4 MB |
| | Before | 20 ms | 14 ms | 41 us | 8.4 ms | 5.6 MB | 3.4 MB |
| | 1.16.0 | 20 ms | 14 ms | 22 us | 1.2 ms | 0.4 MB | 3.4 MB |
| 20,000 people saved, 1,500 messages | 1.15.0 | 113 ms | 101 ms | 80 us | 12.5 ms | 128.6 MB | 11.3 MB |
| | Before | 111 ms | 103 ms | 73 us | 11.2 ms | 128.6 MB | 11.3 MB |
| | 1.16.0 | 50 ms | 44 ms | 28 us | 0.9 ms | 0.4 MB | 9.3 MB |

CPU a message includes the test's own request. The first pass gave 7 to 9% here, not the 24 to 33% of the
test builds: the compiler already did part of it, and saving Community hid the rest. The second pass:

| Change | File | What it does | Risk |
|---|---|---|---|
| Community saves add only what changed | `src/engine/community/journal.rs` | A due save appends the people who spoke to `community.changes`, and the file is written whole on quit, or once the changes outgrow it | Medium: the changes name the exact file they follow, so they never go on a restored or older one. They are not flushed one by one: a power cut can lose the last half minute, a crash loses nothing more than before |
| Records are kept as read | `src/engine/community/users.rs` | A start checks each person instead of unpacking and packing them again | Low: a file written another way takes the long path |
| People are indexed by hash | `src/engine/community/users.rs` | 2 MB less with 20,000 people, and one who gets a channel no longer indexes everybody again | Low |
| JSON objects hash with foldhash | `patches/serde_json` | SipHash was a fifth of a busy chat's CPU | Low: random per process, the crate's own choice without std |
| The first letter rules a command out | `src/commands.rs` | Half the lookups for each command a message isn't | Low: tested against the full rule |
| ISO times are written directly | `crates/streamerz-common/src/fmt.rs` | No pattern to read for every message and event | Low: tested against the pattern |

## Hidden, release builds

`dev/hidden.py`, each run with its own copy of the program:

| Version | With | Hidden RSS | Of it its own | Idle CPU |
|---|---|---:|---:|---:|
| 1.15.0 | alone | 6.7 MB | 0.7 MB | 0.00% |
| 1.16.0 | alone | 6.7 MB | 0.7 MB | 0.00% |
| 1.15.0 | OBS | 13.5 MB | 2.6 MB | 0.00% |
| 1.16.0 | OBS | 13.8 MB | 2.6 MB | 0.00% |
| 1.15.0 | only Kick on | 6.6 MB | 0.7 MB | 0.00% |
| 1.16.0 | only Kick on | 6.6 MB | 0.6 MB | 0.00% |

Earlier numbers of this pass (17 to 25 MB) were wrong: the script ran several copies of one file at once, and
the system never takes back pages that two running programs share. The same happens when an assistant keeps
`Streamerz --mcp` running beside it: those pages are counted for both.

On Windows 11 (`dev/windows-crash.py`, Ryzen 5 5500U, a pretend OBS connected), the release build holds 4.3 MB of its
own. It is in 28 MB when it has just started, gives that back once hidden, and settles at about 3 MB, with no
processor time in a minute and a half. After a crash it is back in 0.4 s and has OBS again after 1.4 s. It took 3.5 to
4 s while Windows' error reporter was waited for.

## Open window

On the real GPU (headless sway), two runs each. Nothing changed by more than the runs differ:

| Version | Window RSS | Window PSS | Idle CPU | 50 messages a second: window | program |
|---|---:|---:|---:|---:|---:|
| 1.15.0 | 53 MB | 38 MB | 0.00% | 13.5 to 13.9% | 5.6 to 5.9% |
| 1.16.0 | 53 to 54 MB | 39 MB | 0.00% | 12.9 to 14.0% | 4.8 to 5.1% |

This table was taken before the work below, on pages where nothing moves by itself.

## Stream page and Ask AI

Release builds of 1.16.0 before and after the page stopped being drawn again with every picture and every
word, on the real GPU. Percent of one core, the window's process:

| What is open | Before | After |
|---|---:|---:|
| Stream page, moving scene with sound at 30 pictures a second, OBS module | 53 to 64% | 23% |
| The same, without the module (screenshots) | 57% | 42% |
| Ask AI, nothing being written | 3.2% | 1.8% |
| Ask AI, an answer 5 seconds in | 30% | 15% |
| Ask AI, an answer 25 seconds in | 37% | 25% |
| Ask AI, an answer 45 seconds in | 43% | 29% |

- One run each, two for the first row. The program itself takes under 1% with the module, about 4% with
  screenshots and about 3% while an answer is written, before and after.
- OBS was a private one with a test scene. The answers came from `dev/pretend-agent.py`, not from a real model.
- OBS's own process took more with the new build: 20 to 21% against 15 to 17% with the module, 16% against 11%
  without. The cause was not looked into.
- The Stream page still costs CPU while its picture moves. It costs nothing when the window is hidden.
- Measured again below with OBS under load, where the page without the module turned out far more expensive.

## The Stream page while OBS is live

The page made OBS lag on a real stream. `dev/stream-cost.py` rebuilds that case: a private OBS (1080p, 30 frames)
with full-screen animated overlays on two canvases, recording in x264, and a release build beside it on the
real GPU. Percent of one core, two runs each; the overlay editor one run each.

| What is open | | Program | Window | Hidden Chromium | GPU, all of Streamerz |
|---|---|---:|---:|---:|---:|
| Any other page | before | 0% | 0% | 0% | 0% |
| Stream page, no OBS module | before | 3% | 99 to 101% | 220 to 249% | 61 to 63% |
| | after | 1% | 12 to 13% | 0% | 4% |
| Stream page, OBS module 1.1.0 | after | 0 to 1% | 20 to 22% | 0% | 13% |
| Overlay editor, an overlay that repaints every frame | before | 6% | 95% | 127% | 27% |
| | after | 3% | 46% | 59% | 20% |

- Before, a hidden Chromium drew every overlay again, at up to 30 pictures a second, whenever the module was
  missing. Now the page shows 5 OBS screenshots a second unless something else is picked.
- With the module on Linux the picture stays on the graphics card: OBS hands the texture over and nothing is copied.
- While pictures show, OBS's count of late frames is read every 3 seconds. When it falls behind they slow down,
  then pause, and the page says so.
- The overlay editor asks for pictures no larger than they are drawn, 20 a second at most instead of 30, and
  only once the last one was taken.
- OBS itself was late with no frame in any run on this computer, before or after: the lag was not reproduced
  here, only its cause. OBS's own CPU moved by more between runs (196 to 314%) than between builds.
- Every other page was at 0% when nothing moves, and Chat at 20 messages a second took 6% and 11%
  (program and window, a test build).

## The window while OBS's picture moves

The page was drawn again as a whole for every picture of OBS. Now new pictures and sound levels go straight to the
layer that shows them. Release builds on the real GPU, two canvases that move, OBS module 1.1.0, percent of one core:

| | Before | After |
|---|---:|---:|
| Window | 15 to 21% | 3.5 to 4.5% |
| Program | 1% | 0.5 to 0.7% |

- Sound levels are read from memory the module shares, not from 20 messages a second, and several questions to OBS go in
  one message.
- Building the drawing crates for speed (`opt-level = 3`) made no difference worth its 9.5 MB.

## Moving images without drawing the window

An image that moves by itself (an emote, the ring of the Ask AI button, OBS's picture) no longer makes the window draw.
`crates/streamerz-live` changes only its pixels: on Wayland in a small surface over the window, on X11 and Windows
in the texture the window already has. Release builds before and after this change, percent of one core.

Linux, on the real GPU (headless sway, Hyprland for the third row):

| What is open | Window before | Window after | GPU before | GPU after |
|---|---:|---:|---:|---:|
| Chat, 12 messages with moving emotes | 43.8% | 2.8% | 20.7% | 0% |
| Chat, 20 messages a second with emotes | 44.2% | 12.2% | 10.0% | 2.1% |
| Chat, 5 messages a second with emotes, Hyprland | 62.3% | 11.0% | 19.9% | 2.4% |
| Stream page, two moving canvases with sound, OBS module | 4.7% | 1.0% | 12.4% | 0% |
| Ask AI, an answer 5 seconds in | 21.5% | 14.0% | | |
| Ask AI, an answer 25 seconds in | 27.2% | 18.5% | | |
| Settings, nothing moving | 0.7% | 0% | | |
| A caret blinking in a field | 2.2% | 1.0% | | |

Windows 11, a laptop with a Ryzen 5 5500U and its own graphics (`dev/windows-cost.py`, test builds of the `fast`
profile, two runs each in turns):

| What is open | Window before | Window after | GPU before | GPU after | Draws a second |
|---|---:|---:|---:|---:|---|
| Chat, 12 messages with moving emotes | 27 to 32% | 3.4 to 3.6% | 6.1 to 6.4% | 4.9 to 5.1% | 34 to 39, now 0 |
| Chat, 20 messages a second with emotes | 41 to 42% | 9.6 to 11.7% | 6.1 to 6.5% | 5.1 to 5.2% | 36, now 5.5 |
| Settings or Chat, nothing moving | 0 to 0.7% | 0 to 0.2% | 0% | 0% | 0 |

The Stream page on the same laptop, with two moving canvases of a private OBS (`dev/windows-stream.py`):

| OBS module | Window | Its GPU | Streamerz | OBS (its cost with the page closed) | Draws a second | Late frames in OBS |
|---|---:|---:|---:|---:|---:|---:|
| With it | 7.6% | 2.8% | 0% | 22.4% (22.5%) | 0 | 0 |
| Without it, by screenshots | 10.7% | | 4.4% | 32.5% (23.3%) | 6.9 | 0 |

- The desktop pays for part of it: Hyprland went from 5.0 to 6.3% with emotes on screen. On Windows its process went
  from about 6 to 7% with emotes, and from 4 to 6% down to 0% with nothing moving, since the window no longer
  waits for every refresh of the screen.
- What is left in a busy chat is the new messages themselves. An answer being written draws 12 times a second, spread
  over laying out and painting text, with nothing in it that stands out.
- Fitting an image to its place went from 292 to 36 microseconds, and painting 11 of them from 145 to 4.6, by
  building that small crate for speed.

## Overlay pages in OBS

What one full-screen source (1920x1080, OBS at 30 pictures a second) adds to a private OBS, which takes 3% of a core and
1% of the graphics card with nothing in it:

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
  again. A film for the module skips all of it.
- OBS's own mixer draws a meter for every video, a fifth of its cost: silent ones are hidden from the mixer.
- A whole look with `dev/test-lighter.py` (4 pages on each of two canvases, chat left as a page): OBS went from 79% to
  23% of a core and from 15% to 8% of the card. A real theme's backgrounds and frames: 75% to 41%, where what is left
  is a chat page that never rests.
- A film of 10 seconds takes about 25 seconds to make and 7 to 70 MB of disk.

## First pass: method

- Bench: the same small test compiled into the code before (`d54d96d3`) and after, `ci-test` profile
  (opt-level 1). The two programs ran in turns, 16 rounds each, 5 trials a round. The tables show the median.
- "Gain" is kept only when the slowest round after beats the fastest round before.
- Control: the Community path, which nothing here changes, took 29.9 ms before and 30.1 ms after.
- The bench was temporary and is not in the repository. Release builds are optimised differently, so read
  the ratios, not the milliseconds.
- Measured before the branch moved onto the final `release/1.16.0`. The history-off shortcut got one more
  condition afterwards (see its risk). The numbers were not taken again.

## First pass: applied

| Change | File | Workload | Before | After | Risk |
|---|---|---|---:|---:|---|
| Match commands without copying the message and alias | `src/commands.rs` | 50,000 messages against 8 commands | 99.5 ms | 61.2 ms | Low: text outside ASCII takes the old path |
| Keep compiled command patterns (64 at most) | `src/commands.rs` | 5,000 messages against 2 patterns | 43.4 ms | 5.2 ms | Low: a pattern that can't be read is logged once, not on every message |
| Plain text skips the emoji search | `src/emotes.rs` | 100,000 words | 16.0 ms | 1.9 ms | Low |
| Emoji search looks the table up once | `src/emotes.rs` | 10,000 words with emoji | 8.3 ms | 6.5 ms | Low |
| No personal 7TV lookup while nobody has a set | `src/emotes.rs` | 200,000 lookups | 12.1 ms | 0.5 ms | Low |
| Emoji picture address built in one string | `src/emotes.rs` | 50,000 addresses | 22.6 ms | 11.5 ms | Low |
| Emoji table borrows its keys | `src/emotes.rs` | Heap of the table once used, standalone program | 135 KB | 42 KB | Low |
| Roles read without copying the user id | `src/roles.rs` | 200,000 role checks of a message | 7.7 ms | 3.0 ms | Low |
| Allowed actions read the same way | `src/roles.rs`, `src/core/chat.rs` | 200,000 checks | 8.5 ms | 3.6 ms | Low |
| Chat lines for overlays copy less text (with the emote changes) | `src/core/chat.rs` | 2,000 lines | 18.0 ms | 9.8 ms | Low |
| Chatters and old lines go without a full search | `src/engine/chatlog.rs` | 3,000 messages, history on | 21.4 ms | 11.6 ms | Medium: tests compare it with the plain rule |
| With history off, no line is built when nobody needs it | `src/engine/chatlog.rs` | 3,000 messages, history off | 10.9 ms | 3.9 ms | Medium: taken only when no line is left, so a sent message is still confirmed |
| Known Kick chatters skip the disk (512 at most) | `src/engine/chatters.rs` | 1,000 messages from 50 people | 1.9 ms | 0.4 ms | Low |
| Overlay preview keeps the picture as it came | `src/overlay_preview.rs` | 500 pictures of 200 KB | 78.6 ms | 4.6 ms | Low: the one kept picture takes a third more memory while a preview is open |
| Studio pictures read their settings in place | `src/core/obs_studio.rs` | 50,000 reads, 16 layers set | 205 ms | 0.3 ms | Low: about 4 microseconds a picture |
| Pipe reader gives a long message's memory back | `src/core/protocol.rs` | Kept after a 1 MB message | 1,024 KB | 64 KB | Low |

## First pass: the whole program, test builds

Hidden, `ci-test` build, no accounts, own config folder, 5,000 messages through the development WebSocket,
three runs each in turns (medians). It includes the WebSocket and Community work, and a few small edits that
were later dropped.

| Workload | CPU before | CPU after | RSS before | RSS after |
|---|---:|---:|---:|---:|
| 5,000 Twitch users, history on | 0.58 s | 0.39 s | 37.8 MiB | 37.1 MiB |
| 5,000 Twitch users, history off | 0.49 s | 0.37 s | 37.2 MiB | 37.2 MiB |
| 25 Kick users, history on | 0.52 s | 0.39 s | 34.7 MiB | 34.4 MiB |

- CPU for a busy chat fell by about 24 to 33% in these builds; see the release numbers above. Memory did not change by more than the runs differ.
- Start to a listening server: about 22 ms before and after. Idle CPU over 2 seconds: 0 before and after.

## Not measured

- The budget with a real Twitch login and a real OBS (the table above uses `dev/fake_obs.py`).
- Real chats.

## Tried and dropped

| Change | Why |
|---|---|
| Reusing the buffer that writes to the window | 3.88 to 3.80 ms, inside the noise |
| Reusing the buffer the window reads into | 14.1 to 13.6 ms in one run, inside the noise |
| Fewer copies in the Community record of a message | 33.7 to 33.1 ms, inside the noise |
| Fewer config copies in the server watcher | Never measured, and runs only when a setting changes |

## Trade-offs not taken

The savings here are estimates, unless they say measured.

| Idea | Would save | Would cost | Recommendation |
|---|---|---|---|
| Keep compiled patterns on each command, not in a shared list of 64 | Compiling again past 64 patterns | More code when commands change | No, unless someone has that many |
| Build our own code for speed (`opt-level = "s"`), not size | 14% of a busy chat's CPU, measured | A program of 58.5 MB instead of 41.4, and 11.5 MB more memory in use | No |
| Leave out the unwind tables | 4.7 MB of the file, no memory | Crash dumps of the system can't be read | No |
| Send previews to the window as raw bytes, not as text in JSON | About a quarter of the preview traffic and its decoding | A second kind of message in the pipe, on both sides | Later, if the preview shows up in a profile |

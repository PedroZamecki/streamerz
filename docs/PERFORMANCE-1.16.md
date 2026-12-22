# Performance pass for 1.16

December 22, 2026, Linux x86_64, 12 threads. Hot paths of a busy chat, the previews and the pipe to the window.
Earlier work is in [Memory experiments](MEMORY-EXPERIMENTS.md) and [Memory Saver](MEMORY-SAVER.md).

## Method

- Bench: the same small test compiled into the code before (`d54d96d3`) and after, `ci-test` profile
  (opt-level 1). The two programs ran in turns, 16 rounds each, 5 trials a round. The tables show the median.
- "Gain" is kept only when the slowest round after beats the fastest round before.
- Control: the Community path, which nothing here changes, took 29.9 ms before and 30.1 ms after.
- The bench was temporary and is not in the repository. Release builds are optimised differently, so read
  the ratios, not the milliseconds.
- Measured before the branch moved onto the final `release/1.16.0`. The history-off shortcut got one more
  condition afterwards (see its risk). The numbers were not taken again.

## Applied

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

## The whole program

Hidden, `ci-test` build, no accounts, own config folder, 5,000 messages through the development WebSocket,
three runs each in turns (medians). It includes the WebSocket and Community work, and a few small edits that
were later dropped.

| Workload | CPU before | CPU after | RSS before | RSS after |
|---|---:|---:|---:|---:|
| 5,000 Twitch users, history on | 0.58 s | 0.39 s | 37.8 MiB | 37.1 MiB |
| 5,000 Twitch users, history off | 0.49 s | 0.37 s | 37.2 MiB | 37.2 MiB |
| 25 Kick users, history on | 0.52 s | 0.39 s | 34.7 MiB | 34.4 MiB |

- CPU for a busy chat fell by about 24 to 33%. Memory did not change by more than the runs differ.
- Start to a listening server: about 22 ms before and after. Idle CPU over 2 seconds: 0 before and after.

## Hidden, release builds

`dev/hidden.py` with `STREAMERZ_VERSION` set. Three runs each:

| Version | With | Hidden RSS | Of it its own | Idle CPU |
|---|---|---:|---:|---:|
| 1.15.0 | alone | 16.5 to 16.9 MB | 0.7 MB | 0.00% |
| 1.16.0 | alone | 17.0 to 18.9 MB | 0.7 to 0.8 MB | 0.00% |
| 1.15.0 | OBS | 22.1 to 22.4 MB | 2.6 MB | 0.00% |
| 1.16.0 | OBS | 23.8 to 25.4 MB | 2.7 MB | 0.00% |
| 1.15.0 | only Kick on | 16.0 to 16.9 MB | 0.7 MB | 0.00% |
| 1.16.0 | only Kick on | 18.0 to 19.7 MB | 0.7 MB | 0.00% |

The memory Streamerz holds itself did not grow. The rest is pages of the program file, which is 3 MB bigger
(38.2 to 41.2 MB) and which the system drops when it needs the room. With OBS the highest run is 0.4 MB over
the 25 MB budget. The own part was read in two of the three runs.

## Not measured

- The budget with a real Twitch login and a real OBS (the table above uses `dev/fake_obs.py`).
- Memory of the open window, Windows, and real chats.

## Tried and dropped

| Change | Why |
|---|---|
| Reusing the buffer that writes to the window | 3.88 to 3.80 ms, inside the noise |
| Reusing the buffer the window reads into | 14.1 to 13.6 ms in one run, inside the noise |
| Fewer copies in the Community record of a message | 33.7 to 33.1 ms, inside the noise |
| Fewer config copies in the server watcher | Never measured, and runs only when a setting changes |

## Trade-offs not taken

The savings here are estimates or unknown, not measurements.

| Idea | Would save | Would cost | Recommendation |
|---|---|---|---|
| Keep compiled patterns on each command, not in a shared list of 64 | Compiling again past 64 patterns | More code when commands change | No, unless someone has that many |
| Build the release for speed instead of size (it uses `opt-level = "z"`), for all or some crates | CPU in a busy chat, not known | A bigger program, and memory with it | Measure with a release build first |
| Send previews to the window as raw bytes, not as text in JSON | About a quarter of the preview traffic and its decoding | A second kind of message in the pipe, on both sides | Later, if the preview shows up in a profile |
| Write Community less often in a busy chat (now at the 50th change, or a minute after the last save) | Disk writes and CPU | Up to that much more lost in a crash | Owner's decision |

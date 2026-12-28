# TikTok capabilities

Streamerz reads LIVE events natively. The optional browser extension supplies one account for signed
search, authenticated reading and chat sends. Public reading works without it. No new polling task is
needed for incoming chat updates.

| Feature | Support |
| --- | --- |
| LIVE chat and commands | Read comments, badges, avatars and received emotes; run TikTok commands and triggers. |
| Sending | Text and Unicode emoji through the browser account; replies use @handle. Message all and sub-action 43001 use the same sender. |
| Channel search | Signed search with names, pictures, follower counts and live state. Pasted profile, video and LIVE links resolve to their handle. |
| Room lookup | Native lookup first; a transient public failure falls back to the connected browser's signed room endpoint. Offline responses stay offline. Reuse the browser device cookie when available instead of downloading an anonymous page. |
| Community | Gifts, likes, follows, shares, subscriptions and joins, with existing triggers and WebSocket events. |
| Stream data | Viewer count, likes, coins, top gifters and observed pause state. Sub-actions 43002 and 43003 read the same state. |
| Deleted messages | Apply incoming message and user-history deletions; remove an affected pin. |
| Pinned comments | Show incoming chat pins and explicit cancellations. A stale cancellation cannot remove a newer pin. |
| Pause and resume | Keep chat connected, show a notice and update isPaused. |
| Background operation | One offscreen browser context; no helper tab. Recreate discarded read contexts. Never automatically replay a chat send. |
| Recovery | Reopening account setup after a failed request rechecks identity and signing state once. |
| Reading ways | Streamerz's own connection, the extension's (on when it is connected) and, when turned on, a hidden Chromium's. Each message fires once; a way that keeps missing what the others got is reconnected. See "Reading a live more than one way". |

Messages over 150 characters, including an @mention, are rejected before sending. The composer retains
the draft. It never posts a silently shortened message. Automation uses the same validation.

## Automation and inspection

Use the MCP `request` tool with `{"request":"StreamerzTikTokState","count":10}`. It returns `stream`,
`topGifters` and current `pins` without making a network request. `count` is limited to 1 through 100.
Authentication follows the other Streamerz requests.

Subscribe to `TikTok` events `MessageDeleted`, `MessagePinned`, `StreamPaused` and `StreamResumed`.
`MessagePinned` carries `action` 1 (pin) or 2 (cancel), the original `chatMessage`, `pinMsgId` and
`operator`. These extend the WebSocket catalog without assigning unofficial Streamer.bot trigger IDs.
Existing TikTok triggers keep their IDs and behavior.

In development mode, `InjectTikTokEvent` accepts an `event` and an object `data`, and runs the real
handler. Supported names are `chat`, `gift`, `like`, `follow`, `share`, `subscribe`, `member`, `roomUser`,
`messageDelete`, `roomPin`, `streamPaused` and `streamResumed`. For example:

```json
{"request":"InjectTikTokEvent","event":"messageDelete","data":{"deleteMsgIds":["123"]}}
```

Explicit bridge recovery is `{"request":"StreamerzTikTokBridge","action":"retry"}`. It reloads
account and signing state; it sends no chat message and opens no login window.

## Boundaries and verification

Native stickers can be displayed but their send encoding is not implemented. Moderation writes, gifts,
likes, follow/unfollow, direct messages, publishing videos and starting or editing a LIVE are not
implemented. A valid signature alone does not establish the endpoint, payload or permission needed for
those operations. They are not shown as working controls.

Pins follow explicit cancellation, deletion, disconnect and stream-end events. Automatic duration
expiry is not inferred: the schema does not establish its time units. Non-chat pin payloads are ignored.

The wire additions use the field numbers and enum values in
[tiktok-live-proto 0.2.4](https://www.npmjs.com/package/tiktok-live-proto/v/0.2.4), documented in the
[connector's schema](https://ttlc.docs.isaackogan.com/schema/). Regression tests cover packed and unpacked
64-bit deletion IDs, pin and control decoding, the real event handler, request authentication and signed
room replies. These additions have fixture coverage; a live moderator deletion, timed pin, pause and
public-challenge fallback have not been observed in this audit (see
[UNTESTED.md](UNTESTED.md)). Sending to a real chat and the signed search were tested.

## Browser setup verification

Set up opens a local guide as a tab in the selected browser's last-used profile. A running browser
keeps its existing window. Chromium refuses internal extension-page URLs opened from another
program, so the guide offers the address and extension folder to copy. Enable Developer mode and
choose Load unpacked in the browser. Streamerz then detects pairing and opens login only if needed.
The guide closes after pairing; the Streamerz dialog stays open and shows progress.

Browser status tracks both extension installation and browser lifecycle (`is_running()` via
`SingletonLock` on Linux, and `lockfile` exclusive share checks / `ToolHelp32` process scans on Windows).
If the browser is closed during streaming, chat displays an actionable notice and Accounts offers
one-click relaunch directly to the TikTok session. Browsers are detected via standard program paths,
`ProgramW6432`, and the Windows Registry (`App Paths`), and display official platform vector marks.

Development builds keep the unpacked extension and pairing in a stable cache folder, separate from
production settings. Reopening setup refreshes the files without requiring an extension reload just
for a changed port or pairing token.

Run `python3 -P dev/tiktok-setup.py path/to/Streamerz` with a development binary. It uses a scratch
Chromium profile on DISPLAY=:99 and checks browser reuse, cold start with a stale lock, dialog
persistence, pairing, automatic login and narrow/wide screenshots. No chat messages are sent.
The 2026-11-05 check reached the login prompt with an empty profile; it did not enter credentials or
verify Windows browser behavior. Live Twitch + OBS resource profiling remains required before release.

## Reading a live more than one way

A live is read on up to three connections at once, each opened to the same room:

| Way | What it is | Default |
| --- | --- | --- |
| Direct | Streamerz's own WebSocket, with the browser's device cookie when the extension gave one. | Always |
| Extension | The extension's TikTok frame opens the live's WebSocket and passes its frames to Streamerz (`relay_open`, `relay_frame`, `relay_send`, `relay_close`; extension 1.5.0 says `"relay"` in its hello). The frame stays open while it relays. | On when the extension is connected |
| Hidden Chromium | A Chromium browser found on this computer, started headless with its own profile. It loads `tiktok.com/robots.txt` and opens the live's WebSocket from there: TikTok's live page hides the chat from a hidden browser, so it is never loaded. About 200 MB and 1% CPU while live. | Off |

The switches are in Accounts > TikTok > settings (`tiktok.extensionFeedOff`, `tiktok.browserFeed`).
Streamerz sends the heartbeats and acks on every way and decodes every frame itself.

Every connection to a room gets the same message with the same ID, so a message fires once, from
whichever way got it first, and the IDs say which way got what. Every 10 seconds (the heartbeat) the
messages older than 15 seconds are judged: a way that was up before one arrived, and lacks it while
every other way that was up has it, missed it. Five misses in a row, with no message it shared with
another way in between, and it is reconnected. A way alone is never judged, and the few comments
TikTok hides from a logged-in viewer don't add up to five.

- Direct and hidden Chromium: reconnected at once. A way that ends by itself is tried again after
  2, 5, 15, 30 and then 60 seconds.
- Extension: first its socket is opened again, then its TikTok frame starts over, then its connection to
  Streamerz is closed so it reconnects with everything new. A socket that fails to open counts the
  same. The extension itself tries a lost connection to Streamerz again after 1, 2, 5, 10 and then 30
  seconds, besides its minute alarm.
- A way that sends nothing for a minute is reconnected (TikTok sends the viewer count every few
  seconds).

The first way's first seconds bring the room's recent comments: they are shown, not run. A way that
joins later gets them too, and they are dropped. Accounts shows the ways ("Connected through: direct,
extension") and the ones being reconnected; `tiktok_bridge` status lists them under `feeds`.

The hidden Chromium ends with Streamerz, also when Streamerz is killed (a parent-death signal on Linux,
`flatpak-spawn --watch-bus` in Flatpak, a job object on Windows). On Linux the profile folders a
killed Streamerz left are removed the next time one starts.

## When the browser's connection drops

Sending goes through the browser extension, so a dropped connection used to lose the message. Now:

- **The page stays.** The extension keeps its hidden TikTok page for 60 seconds after it loses Streamerz, and
  throws it away only when the page itself broke or the login really changed (TikTok renews the same login
  cookie about once an hour, which changes nothing). Coming back with the same page (`resume` in its hello) the
  account and page details are used again, with no new lookup.
- **Messages wait.** A message that surely never left waits in `engine/outbox.rs`, at most ten and for up to
  90 seconds, and goes out in order when the connection is back. It is sent only to the live and from the
  account it was written for.
- **Never twice.** Every change carries a `key`, and the extension (1.7.0, feature `once`) runs each key once and
  repeats its answer. A message whose answer was lost is asked about by key and looked for in the chat before
  it is tried again. When neither can tell, the line says so instead of posting again. The keys live as long as
  the browser is open: its hello names them (`ledger`), and after a browser restart nothing is asked again.
- **It always ends.** Each message is sent, refused by TikTok with its reason, or says it wasn't sent. Refusals
  aren't tried again, and moderation is never repeated by itself.
- **The browser comes back.** If the link stays away for 5 seconds during a live, or a message is waiting,
  Streamerz starts the browser with the extension in the background, without a window, at most once every
  10 minutes (Chromium browsers only). If that can't be done or doesn't work, it says so once. The switch in
  Accounts > TikTok > settings (`tiktok.browserReopenOff`) turns the start off; the warning stays.
- **Off is off.** With TikTok turned off in Settings, Streamerz refuses the extension (`disabled`). It closes its
  page and only looks again with its slow timer.

## Extension installation and connection

Accounts distinguishes an installed extension from one connected to this Streamerz. Set up lists the
copies found in readable browser profiles, including disabled copies, versions and local copies loaded
from another folder. If profile files cannot be read, installation is shown as unverifiable. Detection
does not change the browser's settings.

An installed copy can still need pairing, a browser restart/reload, an update, or TikTok login. The
connection summary shows the current blocker. A refused pairing means the extension reached Streamerz
with an old token; use Set up in that browser again. Explicit pairing takes precedence over an unpacked
copy's original settings. Compatible protocol versions may work across extension releases, while an
older detected copy still gets update guidance. A protocol outside the supported range is refused with
which side needs updating.

Use the store update when available, or the current local copy through Advanced setup. Chromium loads
the unpacked folder; Firefox uses the signed pinned add-on, or its manifest as a temporary add-on in
development. Installing, opening the browser and signing in remain explicit actions. Reading an exact
TikTok handle does not require browser sending to be set up.

The `tiktok_bridge` status tool exposes browser installation evidence, `socketConnected`, `loggedIn`,
`refusalKind`, actual and bundled versions, the supported protocol range and `wsUrl`. It does not expose
the pairing token. Browser metadata may lag an active service worker; the socket's reported version
describes the running extension.

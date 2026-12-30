# Streamerz plan

The spec: what Streamerz is, what was decided and why, the protocols, and what is still open. What was done in each
version is in its release notes; the last section has one line for each.

Streamerz is a light stream automation app in Rust: one small program, a GPUI window and a tray icon, and almost nothing
running when idle. It has the same model as Streamer.bot (actions made of sub-actions, fired by triggers, with
variables, commands, timers and queues), the same data format (it imports Streamer.bot's exports and reads its
`actions.json`) and the same WebSocket, HTTP and UDP servers, so songrequestz, tikstream and existing overlays connect
to it without changes.

Platforms: **Twitch, OBS Studio, Kick, YouTube, TikTok, Streamlabs Desktop**, then the chosen integrations. Every
documented trigger and sub-action of Streamer.bot for those is in scope; `COVERAGE.md` lists each one.

Work goes in versions, with one branch and one pull request each, following `AGENTS.md`.

- [Decisions](#decisions)
- [The window](#the-window)
- [Architecture](#architecture)
- [Protocols](#protocols)
- [Decisions by area](#decisions-by-area)
- [Setup backup](#setup-backup)
- [Setup by the repository owner](#setup-by-the-repository-owner)
- [Definition of done](#definition-of-done)
- [Open items](#open-items)
- [Open points](#open-points)
- [Released versions](#released-versions)

## Decisions

| topic | decision |
|---|---|
| Name / repo | `Streamerz`, repo `streamerz`, public GitHub `PedroZamecki/streamerz`, MIT. Same rules and CI as songrequestz (`AGENTS.md`). |
| Compatibility | Drop-in for Streamer.bot's servers: WebSocket (127.0.0.1:8080, `/`), HTTP (7474), UDP (4242). The WebSocket server is on by default (127.0.0.1:8080, no auth); HTTP and UDP are off by default. GetInfo/Hello report version 1.0.7 (the Streamer.bot API level copied), the instance name (default "streamerz"), and an extra `streamerz` field with its own version. Same requests, events, auth and JSON. songrequestz stays a separate app with no changes; it connects to Streamerz exactly as it does to Streamer.bot. |
| Data model | Streamer.bot's own model and field names (`actions.json` v24: actions, `subActions` with numeric `type`, triggers, queues, groups, commands, timers, globals). Import Streamer.bot export strings from day one. Export works too, so actions can go back to Streamer.bot. |
| Type codes | Built from Streamer.bot.exe's .NET metadata (sub-action/trigger enums and their property names), read with a decompiler, for interoperability only. Only the mapping of codes to names and fields goes into the repo; no Streamer.bot code or data. |
| Unsupported on import | Kept untouched (so a re-export loses nothing), shown disabled, logged once, skipped at run. This applies to C# code, out-of-scope integrations and the later extras. |
| Scripting | No C#. The "Run a Program" sub-action is extended: it runs any exe/script, passes the arguments as JSON on stdin, and reads `key=value` lines or a JSON object from stdout back into arguments. Plugins are WebAssembly (`PLUGINS.md`). |
| Variables | Full Streamer.bot parity: `%arg%`, `~global~`, persisted and temporary globals, user globals, inline functions (`$math()$` style, same names and syntax as the docs), same argument names per trigger. `$math()$` covers a common subset of mXparser: numbers, `+ - * / ^ %`, parentheses, comparisons, `& | ~`, abs round floor ceil min max sqrt exp ln log log10 sin cos tan asin acos atan sign rand/rnd, pi and e; anything else gives NaN with a log line, as Streamer.bot does. `%x:format%` follows .NET format strings in the OS locale (glibc locale data on Linux, Windows' own on Windows). |
| Editor | Native GPUI window + tray (starts hidden), with the same tabs and panes as Streamer.bot: Actions (groups tree, sub-actions list, triggers list), Commands, Platforms, Stream Apps, Integrations, Servers/Clients, Settings, Log. The zinc look, dark and light. Tools: action history (last N runs with their args, re-run), pending queue view (running/queued per queue, clear), test trigger (fire any trigger with sample args). |
| Storage | One `streamerz.json` in the system's configuration folder, whatever program is started: settings, actions, commands, timers, queues, globals, user data and tokens. Gitignored. An overlay's files are in `groups/` and Community in its own file beside it. Written atomically (temp file + rename) with a `.bak` of the previous version. A save after a failed load keeps the damaged settings in a separate `.damaged` copy. |
| Twitch | EventSub WebSocket for chat and every event, Helix REST for sub-actions. A channel read with no account comes through anonymous IRC (`irc.rs`). Broadcaster account plus an optional bot account (chat is sent as the bot when set, as in Streamer.bot). Device-code OAuth with our public client ID, so there's no secret in the exe. |
| Kick | Read through Kick's public Pusher websocket (what kick.com uses): chat, subs, gifts and more, with no login. Individual follows need a source in Accounts > Kick. The official API with OAuth is used to send chat and moderate. Kick requires a secret even for refresh, so the Streamerz Kick app (needs its live test) logs in through the Worker's stateless token helper (it adds the secret and stores nothing). The **user's own Kick app** (client ID + secret pasted in Settings) stays the no-server path and wins when set. Official webhooks are optional, through a user-run tunnel to the local HTTP server, with signatures verified (RSA-SHA256, Kick's public key). |
| YouTube | Read chat and events through InnerTube (what the youtube.com page uses): no quota, no login. The official Data API with Google OAuth, through **the user's own Google client** (Desktop app, pasted in Accounts > YouTube > Advanced, like Kick: nothing shared is shipped) is used to send messages, moderate and set the title/description. If InnerTube breaks, the fallback is the official gRPC `liveChatMessages.streamList`, which Streamer.bot itself uses. |
| OAuth apps | Twitch has a shared app: a public client ID with no secret (device code). Kick has a shared app whose secret lives only in the Worker, with the user's own app as the fallback. YouTube uses the user's own app. No secret is ever in the repo or the exe. |
| Security | Tokens and cookies live in the OS keychain (Windows DPAPI, Linux Secret Service; `streamerz.json` with 0600 when there is none), are revoked on logout and never logged. The WebSocket and HTTP servers refuse browser origins other than local ones (`null`, `file://`, localhost) and an allowlist in Servers; clients without an Origin (apps) are unchanged. Importing actions that run programs asks first. Minimum scopes per account. |
| Stream apps | OBS Studio (obs-websocket v5) and Streamlabs Desktop (its websocket API). Meld Studio and PolyPop are not supported. |
| Integrations | Opt-in and off by default; a disabled one opens nothing. In scope: donations/shops (Ko-fi, StreamElements, Streamlabs, Patreon, Fourthwall, Throne, Tipeee, Treatstream, DonorDrive, Pally, Shopify, Streamloots) and webhooks/remote (Discord, IFTTT, pronouns, Streamer.bot remote instances). |
| OS | Windows + Linux (Wayland, ksni tray). CI releases a Windows exe and, on Linux, the AppImage, the program alone, .deb, .rpm, Arch and Flatpak packages, with signed APT, DNF/zypper, pacman and Flatpak repositories on GitHub Pages so the system updates them. |
| Budget | Hidden window, Twitch + OBS connected: < 25 MB RSS and ~0% idle CPU, measured and written in every PR. Streamer.bot uses ~300 MB. |
| Dependencies | The songrequestz set (tokio single-thread runtime, tokio-tungstenite, futures-util, serde, serde_json, sha2, base64, ksni/zbus, tray-icon/windows-sys, embed-resource), plus **native-tls** (SChannel/OpenSSL, through tokio-tungstenite's feature), **flate2** with miniz_oxide (import/export), serde_json's **preserve_order** (indexmap, so Streamer.bot's JSON keeps its key order), **ring** (signatures and sealing), **socket2** (how soon a dead connection is noticed), **symphonia** (decoding sounds) and **wasmi** (plugins). No webview (wry/tao were removed in 1.1.0: TikTok uses the user's own browser). Pictures are decoded by the window, not the core. The window is the `frontend/` crate (GPUI and gpui-kit), kept out of the core's dependencies. HTTP is a small HTTP/1.1 client written here over tokio + TLS, with keep-alive per host. **tokio-native-tls** (the crate tokio-tungstenite's native-tls feature uses, for HTTPS), **regex-lite** (If/Else, While, Switch and regex commands; .NET's backreferences and lookaround aren't supported). Anything else needs a question first. |
| TikTok | Public LIVE reading is native through `webcast.rs`. The optional extension is the single account for signed search, authenticated reading and sending (`tiktok_bridge.rs`). It uses TikTok's own scripts in an offscreen browser frame, with no visible helper tab, and recovers discarded contexts on demand. Chromium background mode permits use with all browser windows closed. Separate broadcaster and bot logins are retired; reader cookies are requested from the browser only when connecting and remain in memory. Each Streamerz pins one extension version (`EXTENSION_VERSION`: the copy it writes to disk and the signed Firefox add-on it downloads) and accepts a range of message protocols, so store copies that update themselves keep working; outside the range the setup says which side to update. Firefox gets an MV2 build with a persistent background page; AMO signs it unlisted, and `publish-extensions.yml` (manual `workflow_dispatch`, with independent per-store tracking) attaches each signed version to a prerelease tagged `tiktok-extension-vX.Y.Z`, where Streamerz downloads it. |
| Chat commands | Commands keep Streamer.bot's `sources` bitmask (Twitch 1/2/8, YouTube 1024, Kick 2097152, TikTok 4194304), so each command chooses its platforms. Built-in commands (`!commands`, `!command add/edit/remove`, `!command platforms`, `!so`, `!uptime`, `!title`) are normal commands created on first run, editable and disable-able. Replies go to the platform the command came from; a command can opt in to reply on all connected platforms. |
| Not in scope | Meld, PolyPop, Elgato, VTube Studio/Voicemod/Speaker.bot/TITS/Crowd Control/HypeRate/Pulsoid/Lumia/Streamfog/mtion, the Streamer.bot website integration/cloud, C#, and Streamer.bot's own plugins. |

## The window

The window is GPUI. Application behavior belongs to a toolkit-independent core (`src/core/`, kept so by
`core/boundary.rs`), and every core operation is available through MCP. The window displays core state and
submits core operations; it doesn't own validation, persistence, platform behavior or automation rules.

Shared controls use GPUI Component in the shadcn family, with Lucide icons and the zinc theme. Custom
controls, when needed, live in `frontend/src/controls/`.

The backend launches the window as a separate process of the same executable (`--frontend`). Hiding exits
it and releases its renderer; the backend, tray, integrations and MCP keep running. They talk over
inherited anonymous pipes and the shared core request dispatcher, with event-driven updates.

The GPU draws the window; the processor draws it when the GPU can't, without asking. Before the window
starts, the core picks software for Settings > Appearance > Software rendering (also in the tray menu),
`STREAMERZ_SOFTWARE_RENDER`, a GPU that failed earlier in this run, or no render node on Linux, and hands
the window the environment its graphics libraries read: Mesa's llvmpipe or lavapipe on Linux, Direct3D's
WARP on Windows. On Windows the patched GPUI (`patches/gpui-pre-windows`) also switches to WARP by itself,
with the window open: no GPU can make a device or show the window, three frames in a row fail, the first
frame with text comes out one flat colour (the GPU drew nothing), or the device is lost a third time. A
window that ends before it opens, or crashes in the GPU code (Linux's renderer gives up after ten GPU
errors), is started again in software. The renderer's warnings go to the log, with what draws the window.
Switching by hand reopens only the window.

## Architecture

- `main.rs`: config, shared `Status`, and the single-thread tokio runtime.
- `src/core/`: the application's rules, with no toolkit: pages, forms, dialogs, settings, the assistant. The window is
  the `frontend/` crate, a child process of the same executable that the core serves over pipes.
- `crates/streamerz-schema`: Streamer.bot's data types (serde, unknown fields kept as raw JSON so nothing is lost) and
  `types.rs`, the table of codes and names. `crates/streamerz-common`: formatting, math, zip and files.
  `crates/streamerz-live`: images that move without drawing the window.
- `engine.rs` and `engine/`: trigger dispatch, action runner, queues (blocking or concurrent, pause), random and weights,
  always-run, nested actions, signals, delays (timers on tokio, never polled), variables and inline functions, history
  and pending.
- `servers.rs`: WebSocket, HTTP and UDP servers, plus WebSocket clients and custom servers (from triggers).
- `http.rs`: the small HTTPS client. `oauth.rs`: device code, PKCE with a loopback listener, refresh.
- `mcp.rs`: the MCP server (`Streamerz --mcp`, stdio), which drives a running Streamerz through its WebSocket.
- One file or folder per platform, app and integration (`twitch.rs`, `obs.rs`, `kick/`, `youtube.rs`, `tiktok/`,
  `slobs.rs`, `spotify/`, `donations/`...). Each is a task started only when enabled and stopped on disable (`watch`
  config, like songrequestz).
- `voice/`: `Streamerz-Voice`, the neural voices, a program of its own.

Event flow: a platform task parses an event, turns it into a trigger and its arguments, and passes it to the engine;
the engine runs the matching actions and emits WebSocket events. Sub-actions call back into platform handles through
channels, never through shared locks held across awaits.

Five repositories, one project: `streamerz` (desktop), `streamerz-web`, `streamerz-extension`, `streamerz-relay` and
`streamerz-obs` (the OBS module). The same rules in each: protected `main`, a pull request with a `ci-ok` gate,
conventional commits, automatic signed releases. Each part's release has a `component.json` (version, protocol range,
oldest desktop), so the desktop picks the newest one that fits, and works with older ones too.

## Protocols

References: verify each one before building on it.

### Streamer.bot servers
- WebSocket: `Hello` on connect, with `authentication {salt, challenge}` when auth is on.
  `Authenticate`: `base64(sha256(base64(sha256(password + salt)) + challenge))`. Auth is enforced only on
  privileged requests unless set otherwise.
- Requests: Subscribe, UnSubscribe, GetEvents, GetActions, DoAction, GetBroadcaster, GetCredits,
  TestCredits, ClearCredits, GetInfo, GetActiveViewers, GetCodeTriggers, ExecuteCodeTrigger, GetCommands,
  TwitchGetEmotes, YouTubeGetEmotes, GetGlobals, GetGlobal, TwitchGetUserGlobals, TwitchGetUserGlobal,
  SendMessage, GetUserPronouns.
- Event categories and names come from the real Streamer.bot's `GetEvents`.
- songrequestz's `src/streamerbot.rs` is a working client to test against.
- HTTP: `POST /DoAction {action:{id|name}, args}`, GetActions, GetCredits, TestCredits, ClearCredits,
  ClearFirstWordsCache, and optional static file serving.
- UDP: `{"request":"DoAction","action":{...},"args":{...}}`.

### Export string
- `base64("SBAE" + gzip(JSON))`. The JSON has `meta {name, author, version, description, autoRunAction,
  minimumVersion}` and `data {actions, queues, commands, timers, websocketClients, websocketServers}`.
- Older exports name the sub-action list `actions` instead of `subActions`; accept both.

### Twitch
- Device code: `POST https://id.twitch.tv/oauth2/device`, then poll `/token` at the given interval until
  approved (login only), and refresh after that.
- EventSub WS `wss://eventsub.wss.twitch.tv/ws`: after `session_welcome`, create the subscriptions through
  Helix; handle `session_keepalive`, `session_reconnect` and revocation.
- Chat comes from `channel.chat.message` and other `channel.chat.*` subscriptions; it's sent with Helix
  `POST /chat/messages`.
- Third-party emotes for the emote-added triggers: BTTV/FFZ through REST at connect, 7TV through its
  event API websocket. Each is only on when a trigger uses it.

### OBS Studio
- obs-websocket v5 `ws://127.0.0.1:4455`: `Hello`, then `Identify` (sha256 auth like above, with event
  subscriptions), `Request`/`RequestResponse`, `Event`, and `RequestBatch` for raw requests.

### Kick
- Pusher `wss://ws-us2.pusher.com/app/<key>?protocol=7`: subscribe to `chatrooms.<id>.v2` and
  `channel.<id>`. Look up the chatroom/channel ids from the slug at connect.
- Official API `https://api.kick.com/public/v1/` (chat, moderation, channel). OAuth 2.1 with PKCE and the
  secret at `https://id.kick.com/oauth/token`. The redirect is on loopback; Kick's docs warn about a
  `127.0.0.1` rewrite bug, so use the workaround they give.
- Webhooks: the HTTP server gets a `/kick` path, with RSA-SHA256 signature checked against Kick's public
  key.

### YouTube
- InnerTube: find the live video from the channel's `/live` page, then call
  `youtubei/v1/live_chat/get_live_chat` with a continuation, waiting the `timeoutMs` the server returns
  (the server sets the pace; this is the one poll that can't be avoided).
- Official Data API v3 to send, moderate and set the broadcast title/description.

### Streamlabs Desktop
- Websocket API `ws://127.0.0.1:59650/api/websocket` (plain JSON-RPC text frames, no SockJS framing), token auth, JSON-RPC to the
  services (scenes, sources, streaming, recording, replay buffer).

## Decisions by area

### Streamer.bot and its codes

- Streamerz-only codes are kept on export, skipped by Streamer.bot and said so in their description: 99300-99306 sounds,
  99320-99327 voices, 99340-99342 AI steps, 99450-99499 TikTok, 99500-99599 Twitch, 99600-99649 Kick, 99650-99699
  YouTube, 99700-99706 moderation on every platform (`docs/MODERATION-FEASIBILITY.md`), 99720-99739 every platform,
  99740-99749 Discord, 99750-99779 OBS Studio, 99780-99790 text, data and the clipboard, 99802 and 99834-99845 Spotify
  and song requests, 99803 countdowns, 99880 Overlay, 99881 Set Overlay Control, 99910-99932 Pear Desktop. Check
  `types.rs` before taking one. Names follow Streamer.bot's (`TwitchDeleteChatMessage`, as its C# method is called).
- Where Streamer.bot has the sub-action, its code is kept and there is no Streamerz copy (2026-11-21).
- Steps that work on every platform sit beside the ones of each platform. Where: "The platform it came from", or the
  platforms ticked. One that can't do it is skipped with a line in the log.
- Unmapped sub-actions keep the JSON editor until their form has explicit types; never guess a field's type from its name.
- Speech recognition and voice control were retired for 1.6.0.

### Actions, triggers and forms

- Show names, store ids. A gift or a reward is matched by its id, and its name is only for reading.
- Separate triggers of an action are alternatives, and each can queue its own run.
- New gift triggers run when the combo ends; older ones without the field keep running on every update. Coin bounds use
  the quantity so far times the unit's value, and zero means no bound. Never guess the end of a combo with a timer.
- Never retry a send whose outcome isn't known.
- A step that failed or was skipped is never shown as done, and done here never means delivered there.
- Recipes made of ordinary steps come before new types of step. A new event needs clear rules for its first value and
  its reset: a threshold is one crossing, not a match on every update.
- Not decided, each needs a design that keeps compatibility: triggers for any platform with shared arguments, threshold
  events, generic success and error arguments.
- Drafts, timers, templates and integrations that aren't finished are never turned on silently to make setup look shorter.

### Platforms

- No assumed permissions: the platform answers, and its answer is shown. New permissions are asked only when a tool needs
  them, so nobody is logged out by an update. Our role in each chat is asked at connect.
- **Twitch.** Sending to this chat only in a Shared Chat is out: Twitch takes `for_source_only` only with an app token,
  which needs a client secret a desktop program can't keep. Not deliverable without IRC or PubSub: Modiversary and
  community goals. Triggers that must poll (viewers, present viewers, next ad) do so only while live and used.
- **Kick.** Follows come from a source picked in Accounts > Kick (decided 2026-12-13): Automatic, kick.com session,
  Streamerz relay, Streamlabs or Off. Kick's public feed carries none: 31 minutes on a live channel showed 491 new
  followers and no event. Kick's own activity feed gets each follow as `FollowerAdded` on
  `private-channel_<channel id>` of `wss://realtime.us-east-1.platform.kick.com/connection/websocket` (Centrifugo), with
  a channel token from `POST web.kick.com/api/v1/realtime/auth/channel` that needs the kick.com website session
  (`session_token` as `Bearer`). The documented route is the signed `channel.followed` webhook, which needs a public
  address. No follow is ever made up from a change in totals. Streamlabs gives no broadcaster id, so the watched channel
  is checked against the Kick login first; it also misses a quick re-follow.
  The public API has no chat modes, moderators, VIPs, pins, raids or polls: not done. Pinning was tried and removed at
  the user's request: only Kick's website session can do it, and a second browser just to log in took about 774 MB. Kick's
  open request for a pin API is KickDevDocs issue 417.
- **YouTube.** The Data API has no chat modes and no pinning: not done. YouTube's game and vertical live stay a manual
  step in Studio (no public API, and no browser extension for this).
- **TikTok.** Reading is native, plus the extension's and, when turned on, a hidden Chromium's: each message once, and a way
  that keeps missing what the others got is reconnected. An extension-free mode was studied (2026-12-04): it works on
  Chromium through the DevTools pipe and a profile of its own, but the automation flag must be turned off or search breaks,
  a headless browser costs 430 to 490 MB against about 107 MB for the extension's page, and Firefox has no CDP. The
  extension stays the main path. Requests that change something carry a key and run once (`once`, protocol 2), and a
  connection that comes back resumes the same page (`resume`). Messages go out in order, 2 s apart by default.
  TikTok's web has no message delete or pin.
- **Spotify** keeps "your own Spotify app": the development mode allows 5 users per app. Moving a request up the queue is
  out: the Web API can't reorder its queue. Song requests follow Songify.
- **Streamlabs and StreamElements** points, custom alerts, skip alert and giveaway are left out until there is a live
  account to test against.
- Moderation lists always say where they come from and how complete they are. History seen here is never shown as a
  platform's full list. Phrase rules start Off; at most 20 at once, 2 a second per platform and once a minute per person.

### The window and its pages

- The sidebar keeps every page one click away: no More menu. Keep history off unless asked, and keep Streamer.bot's names.
- What sends, costs, restarts or needs the user stays written on the page, not only in a tooltip.
- What a page's action failed with is a red notification and never pushes the page down; forms and dialogs keep their
  error beside the field.
- What moves by itself never draws the window (2026-12-23): `crates/streamerz-live`, one crate that both renderers ask.

### Ask AI

Decided 2026-12-22 to 24.

- One small panel with the agent, the model and how hard it thinks. Three permissions: confirm changes, apply directly, full
  access. Only the window can give full access.
- It goes on by itself after a lost connection, a usage limit, a crash or an agent that went silent. Chats are on disk.
- Compared with T3 Code's chat, left out: several agents at once, git, terminals, schedules, titles made by a model (they
  cost quota), voice, more MCP servers.
- AI inside actions is three general steps (Get Recent Chat, Ask AI, For Each) and one trigger (Chat Gathered), not one
  feature. Only agents that can be kept from every tool (Claude Code, Codex) and AI services read what viewers wrote.
- AI services (2026-12-29): the streamer's own key, or a model on this computer, asked over HTTP with no program to start.
  Each has a limit an hour and a day, on by default. A key only goes in: no page, tool or log gives it back.
- Chat is answered by gathering, not message by message: filtered here first, then one question for several messages. The
  template **AI answers chat** has every part of it as a setting.
- OBS's picture goes to the window alone, never to MCP or an assistant: assistants get the scene drawn from its layout.

### Recovery, parts and updates

- Everything recovers by itself (2026-12-22): keep trying quietly, answer late rather than never, and speak up only when a
  person has to do something. The rules are in `docs/RECOVERY.md`, checked by `core/boundary.rs`.
- Add-ons (the OBS module, the browser extension) come from their own GitHub releases, listed in a `SHA256SUMS` signed by
  that part's key. OBS files are placed only after the person agrees and never while OBS runs them. Development builds
  use the ones built beside them.
- Modules: one that is off opens nothing, loads nothing and leaves the menus. Actions that use it stay, and the steps that
  need it are skipped with a note. A new profile starts with the platforms and OBS off.
- Updates that need permission keep asking for it, with a private staging folder.

### OBS and the Stream page

- No NDI (2026-12-15). The preview is OBS's own picture, handed over by the module on the graphics card. Without the module
  it is 5 screenshots a second (2026-12-23). The other modes stay: drawn view, raw feed, and a hidden browser for overlays,
  only when picked.
- The page watches OBS's late frames, slows down and pauses by itself. With the window not focused it asks for nothing.
- Vertical links are Aitum's own, and transitions follow the main ones on the vertical canvas.
- Overlays that never change become films (2026-12-23), after asking, and everything can be put back.
- A selected main stream is confirmed before the extra destinations start, and stops last. A main stream that wasn't picked
  is never started. A platform guessed from an output's name is a hint, never a verified link. Unknown isn't stopped.
- HUD cutouts leave the source's own filters alone.
- An overlay is known by the mark in its address (`?streamerz=`), on any host.

### Templates and overlays

The guide is `docs/OVERLAYS.md`.

- What is shared is a **template**. An **overlay** is its own thing, inside a template or by itself. A page for an OBS dock
  is an overlay too: there is no separate dock. An overlay is not a group of actions, and can be connected to one.
- The file is a zip named `.streamerz`. Pasted text stays for actions alone.
- Pages may send chat and run actions, only the group's own and only what the manifest declares and the import shows.
- Files live on disk with no size limit; sizes are shown. The bundled examples are ordinary files made with the same
  tools, so people can read and copy them.
- Import from an address: yes. A `streamerz://` link: later.
- An update keeps the values already set and everything changed here. New parts come turned off.
- Not in scope: a hosted gallery made by Streamerz itself, a visual page designer, a template's code inside our process.
- Not done: keeping both when a different group of the same name is here (it is replaced, and the question says so).
- obs-websocket can't add a dock, so its steps are shown. Writing OBS's own list would need OBS closed.
- No new port, thread or timer, and nothing is computed for a feed nobody listens to. A page has one WebSocket: a browser
  keeps only six event streams open to one address.
- Reused looks are avoided: `docs/OVERLAYS.md`, "Style", says what makes an overlay look generated.

### Sounds and voices

The guides are `docs/SOUNDS.md` and `docs/VOICES.md`.

- Nothing loads until it is used: no thread, device, browser or download for someone who never uses it.
- Symphonia decodes, and the output is the system's own (PulseAudio loaded when needed, WASAPI), with no audio crate.
- Neural voices are a program of their own, `Streamerz-Voice`, over stdin and stdout: it bundles espeak-ng and is GPL, while
  Streamerz stays MIT. It is downloaded on request, checked by its hash, and never in the packages.
- New voices come with Streamerz's updates: no catalog is fetched in the background. A loaded voice stays loaded by
  default. Copying a voice needs consent. Training a voice from nothing isn't offered.
- Later: saved test sequences and countdown buttons of an overlay, the waveform and pictures of videos, font samples, a grid
  view, dropping files on the window, Play on a device.

### Community and memory

- Every Community record and its statistics are kept across restarts. Memory is saved by making each one smaller, never by
  deleting people. The numbers, and what was refused, are in `docs/PERFORMANCE.md`.
- Performance numbers count only from release builds. Our own code isn't optimized in development builds.

### Account, website and hosted parts

- Streamerz works fully signed out. The Streamerz API is used only where a server secret or a check of ownership can't be
  avoided. The account is kept apart from the platforms' accounts, and its sign-in lives in the system's own store.
- Installed packs go on working offline. Free and official packs are signed files on the site, with no account.
- The service contract, the rollout of each provider and the test matrix are in the
  [Streamerz Web 1.11.0 integration plan](https://github.com/PedroZamecki/streamerz-web/blob/main/PLAN.md#streamerz-1110-desktop-integration).
- StreamElements waits for its OAuth app. Hosted Streamlabs stays off during its review.

### Extensions (a proposal, not agreed)

Plugins run inside Streamerz as WebAssembly (`PLUGINS.md`). Proposed beside them: extensions as programs of their own, in
any language, that talk to Streamerz over the local WebSocket. An `extension.json` would declare their triggers,
sub-actions and settings, and a game's integration that freezes couldn't touch Streamerz. New runtimes (Rhai) and
dependencies need their own decision. The phases are in Open items.

## Setup backup

Study: OBS reads its collection list only at start and rewrites its files on every switch and on exit,
and obs-websocket can't import a collection or quit OBS, so a restore writes with OBS closed (Streamerz
waits for it to exit, writes atomically, offers to start it and checks the result over the websocket).
OBS's own export carries no media and resets devices. Media doesn't compress and xz or zstd -19 cost over
200 MB of RAM, so text is deflated (already built in) and media stored as is: no new dependency.

Decided for 1.15.0:

- It ships with local setup backups only. Online ones are off: the website has no R2 binding.
- What goes in is chosen by category, and restoring a selection leaves the others alone.
- Files are stored once by SHA-256, and each snapshot is complete on its own. Paths are stored as tokens at their JSON
  places, and secrets apart. A user's file with other content is never overwritten, and plugin programs are never copied.
- Online: free accounts get 5 MB and one snapshot without scene media or sounds. US$0.50 a month gives 100 MB and five
  snapshots. US$1 a month gives 300 MB and ten. Plans are given by hand until there is a checkout.
- The manifest and file parts are encrypted on the desktop. PBKDF2-HMAC-SHA256 derives a key from the passphrase and the
  account's salt, and each computer protects its saved key. AES-256-GCM seals parts of up to 8 MiB with a nonce derived from
  the content using HMAC, so parts the account already has are skipped. The server sees categories, dates, sizes and
  sealed hashes. Names, paths, labels and file contents stay encrypted.

### Online setup backup contract (v1, both repositories)

Under `/api/v1/desktop/setup/`, with the desktop's access token, behind `SETUP_BACKUP_ENABLED`; sealed
parts live in the R2 bucket bound as `SETUP_BACKUPS` at `u/<user id>/<hash>`, owned rows in `private`.

- `GET quota`: `{plan, limitBytes, usedBytes, maxSnapshots, media, salt}` (`salt` for the passphrase key,
  made once per account).
- `POST parts/check` `{hashes: [...]}` (at most 1,000 SHA-256 hex of sealed parts): `{missing: [...]}`.
- `PUT parts/<hash>`: the sealed bytes, at most 32 MiB (bigger files go in several parts); the server
  checks the hash and the quota (413 over it) and stores it once.
- `GET parts/<hash>`: the sealed bytes, only to their owner.
- `POST snapshots` `{manifest, parts: [...], label, made, kinds: [...]}` (`manifest` sealed and base64,
  at most 1 MB; every part already stored): `{id}`; over the snapshot count the oldest goes first.
- `GET snapshots`: `[{id, label, made, size, kinds}]`; `GET snapshots/<id>`: `{manifest, parts}`;
  `DELETE snapshots/<id>`: parts no snapshot uses any more are deleted.
- Errors: `{error}` with `quota_exceeded` (413), `media_not_in_plan` (403), `not_found` (404),
  `setup_backup_disabled` (404). `GET /api/v1/capabilities` says `setupBackup: true` when it is on.

## Setup by the repository owner

Once.

- Twitch: dev.twitch.tv, Register application. Client type **Public**, redirect
  `http://localhost`, category "Application Integration". Enable Device Code Grant. Put the client ID in
  the code (it's public).
- Google: nothing for the owner (each user makes a Desktop OAuth client; README has the steps).
- Kick: the Streamerz app is registered and its client ID pinned; its secret goes in the Worker only. A user can make
  their own app instead at kick.com, Settings, Developer; README has the steps.

## Definition of done

For every item:

- It works against the real service, live where possible, and side by side with the real Streamer.bot
  for behaviour and JSON shapes.
- Its `COVERAGE.md` items are ticked, or struck through with the reason.
- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` and the Windows check
  pass.
- One test for each piece of non-trivial parsing or logic (Streamer.bot JSON, event parsing, variable
  expansion), with no frameworks.
- Hidden RSS and idle CPU are measured, written in the PR description, and within budget.
- README (user-facing) and DEVELOPING.md (dev notes) are updated, and the item is ticked here.

## 1.17.1

- [x] Face filters work without Streamerz: looks, layers and timed effects are picked and played in OBS (filter
  properties, hotkeys, obs-websocket requests any program can send) and kept in the scene collection. Streamerz is
  a remote: its sub-actions send the requests and keep no rules of their own.
- [x] Timed face effects (a hammer that goes BONK, and more): played once, data made of JSON and 3D shapes or GLB
  models, played and created from scratch by sub-actions and MCP.
- [x] Add-ons install and update with OBS open, then say to restart OBS.
- [x] More overlay sets (Liner Notes, Mission Control, Night Market).
- [x] Every set draws the platform icons in its own style.
- [x] Overlays show only once everything in them is loaded.
- [x] The floating window is styled in itself, like a page in Word: press a name, a message or a box and change its font,
  size, colour, side, outline and box; columns with a dragged edge; ten looks to start from, a window of the nineties
  among them; undo. Only the changes are saved (`design`), and MCP sets the same.
- [x] Its tools fill the window's width at any size. Made-up messages try a window on its own: a button, one after another,
  the ones of a form, or an assistant's by MCP, which can also style, undo and look at the result.
- [x] Cards for links of known sites (Twitch, YouTube, Spotify, Kick, TikTok, SoundCloud) in Chat, user cards and floating
  windows, each site with its switch.
- [x] Each platform's own badges, up to 3 for each person (or as many as wanted) and all of them on the user card.
- [x] Pictures keep their place while they load, in Chat, floating windows and overlays.
- [x] TikTok's own smileys in the emote picker. A fan club's stickers can't be offered: TikTok tells no page which a person has.
- [x] Website: new sample streamers (none reused from Departures), widgets that really work (music, camera, hype
  train), the sound button on the overlay preview, previews shown when loaded, smooth on phones.

## 1.17.2

- [x] TikTok messages keep going when TikTok stops answering its page in the browser: a new page is opened and the
  message goes from it, once.
- [x] A Kick reply that is refused goes as a message of its own.
- [x] A message that fails is an error in the log, with what the platform answered and how sending had gone before it.
- [x] The log says much more: each start and how things stand, every connection, request, command (also the ones not
  allowed or waiting), action and shortcut. Never what was written in chat, a login or the home folder's name.
- [x] A new Log page: earlier runs, one part of the app at a time, search, previous and next problem, the lines around
  one, and a single file to send with the last 3 days.
- [x] Keep delivery notices on Chat and out of floating chat and overlays, including their history.
  Put TikTok browser events, send attempts and OBS module results in the app log.
- [x] Shortcuts on Windows work when another program holds the same combination, for F12 alone, and for the keypad
  whatever Num Lock says.
- [x] The tests clean up after themselves, which had filled a disk.

## Open items

### Face filters (1.17.0)

- [x] A plugin of its own in OBS for Windows and Linux: finds and follows up to three faces, draws 43
  looks (solids, models, pictures, paint, effects, bends, colours) and own pictures. Nothing runs while nothing is on or the camera is hidden.
- [x] The Face filters page, sub-actions 99770 to 99773, triggers 99774 to 99779 and 99791 to 99793, `obs_face` in MCP,
  own looks, both languages.
- [x] Measured and tested on drawn heads on Linux, with software and integrated graphics.
- [x] Drawn, failing, recovering and measured with Direct3D 11 on the Windows laptop.
- [x] Every camera picture is shown only with the face found in it, on stream and in the preview, checked with a person's film
  played as a webcam.
- [x] The voice stays with the lips: recorded with a whole OBS on Linux and Windows and taken apart, 0.00 ms apart.
- [x] On Windows in a whole OBS (docs/TESTING.md).
- [ ] The same with the add-on that GitHub builds.
- [ ] With a real camera and real people: glasses, beards, darker rooms, moving fast.
- [x] As quick as the computer allows, with the choice left to the user: Automatic, Never delay, Lightest or Always exact.
- [x] A look sits on the picture that is shown: the head is moved on to the camera's own time, not the clock's. The
  picture waits only on a computer that needs it, within a limit, and the microphone waits with it.
- [x] A camera that got slow or stays behind: the page says which, drops the old pictures, and keeps the camera from
  slowing down in the dark after a yes. By itself at every start of OBS when that is turned on. The rest is under Advanced.
- [ ] By hand, on Linux and Windows: a real camera in a dark room, and a real microphone that waits.
- [x] Your own effects: 3D models (.glb), pictures, sprites, shaders, springs, triggers and values from Streamerz, in an
  open format an assistant can write, check and see through MCP. "Make your own" on the page.
- [x] Try a look on your own camera before viewers see it.
- [x] The models run on the graphics card OBS already uses (OpenGL 4.3, Direct3D 11): about 0.1% of a processor with 12
  threads. The processor runs them only where the card can't.
- [x] Blur, dim, grey or take away what is behind a person, on the card, in the same picture. It never shows the room by accident.
- [ ] Replace it with a colour or a picture.
- [x] Better looks in place of the first ones: Lynx, Aviators, Petals and Ember, and the weakest three gone.
- No recognising of who someone is, no age and no gender, now or later.

### Releases and measurements

- [ ] Later: split the main crate (planned for 1.17), tool names in Portuguese.
- [ ] 1.16.0: verify against live OBS Studio plugins, live platform accounts (Twitch, Kick, YouTube, TikTok, Streamlabs, StreamElements), native Windows execution, release signing, and GitHub Actions CI.
- [ ] 1.15.0: run the full release checks and measure hidden memory and idle CPU with isolated settings.
- [ ] 1.12.0: run the full release checks and measure a hidden window with Twitch and OBS connected.
- [ ] Sign each release's checksums with the Streamerz Ed25519 release key in CI and pin the release key and an offline backup key in the app (keys pinned and CI secret set 2026-12-05; tick after the first signed release updates cleanly). The updater refuses an update whose signature or checksum does not match. Authenticode through SignPath waits for its approval and is not a release blocker.
- [ ] Bring the existing production window forward on a second launch, on Linux and Windows.
- [ ] Add a notification dialog for login expiry, updates, stream endings and automation toasts, enabled by default.
- [ ] Investigate free trusted signing and SmartScreen reputation for Windows releases.
- [ ] Prepare SignPath Foundation onboarding, Windows metadata and a verified signed artifact flow that preserves build reuse.

Hidden memory and CPU with the real connections, asked for by several versions:

- [ ] 1.13.0: measure hidden memory and idle CPU with Twitch and OBS connected (needs a test Twitch account, so
  the real logins are never renewed by a measured copy).
- [ ] 1.9.0: measure hidden RSS and idle CPU with Twitch and OBS connected before closing the version.
- [ ] Complete Windows and real Twitch + OBS profiling. Linux release-profile synthetic, restart,
  sustained SSD, allocation, and UI reclamation comparisons are in `docs/PERFORMANCE.md`.

### Streamer.bot parity

`dev/scenario-todo.py` lists the codes no scenario covers yet.

- [ ] 10. Connections and polling: Twitch EventSub sessions, raids, ads, viewer counts, present viewers, 7TV/BTTV emote
  changes, YouTube monitoring and statistics, TikTok connection and stream, Streamlabs Desktop connection, remote
  instances, TreatStream, local Spotify (`todo` in `tests/excluded.json`).
- [ ] 12. Live checks script and checklist (`dev/stream-check.mjs` and `docs/UNTESTED.md` are a start).
- [ ] 15. Hotkeys, inputs and MIDI: keyboard simulation, mouse click trigger and MIDI In/Out. Speech recognition and voice control were retired for 1.6.0.
- [ ] 16. Streamer.bot Decks, Stream Deck and HTML overlay: Stream Deck sub-actions and triggers and Decks item/page controls.
- [ ] 17. File I/O, file tail, watcher and process triggers: File sub-actions (write, read lines, read specific/random line, file/folder exists, set file tail state), file watcher triggers, file tail trigger, process started/stopped triggers.
- [ ] Undecided: a Learn button on the MIDI trigger, which fills in the device and note from the next message.
- [ ] 45+. Later extras, one phase each, order chosen then (see Decisions).
- [ ] Review the remaining gaps against Streamer.bot's current list of triggers, sub-actions and requests, check each on
  the real thing, and agree priorities with the owner before adding phases. (The audit of 2026-10-31 asked for it; what
  doesn't fire is said on each page of `docs/reference`.)
- [ ] Introduce testable boundaries for the features of 1.4.0, with Linux and Windows
  platform tests. Migrate existing code incrementally.
- [ ] Introduce testable service boundaries for OBS and Spotify so their connectors can be replaced
  without changing action behavior.

### Platforms

Kick follows and the Streamerz Kick app:

- [ ] Kick follows: use signed individual `channel.followed` events for the watched broadcaster. The hosted relay and the local app route require live verification and deployment before this is complete.
- [ ] kick.com session (local, free, nothing on our servers): the user signs in to kick.com once in a
  browser window Streamerz opens with its own profile, Streamerz keeps the session sealed, opens the
  realtime connection and the private channel, renews both tokens before they expire (connection 2,700 s,
  channel 3,600 s), and runs Kick Follow per `FollowerAdded`, without repeats. When Kick stops giving a
  channel token the card says the kick.com session ended. Undocumented: Kick can change it without warning.
- [ ] Streamerz relay (official webhooks, on the owner's Cloudflare): only for accounts the owner turns on
  by hand (later the paid plans from US$0.50); only for the channel of the Kick login on that desktop; the
  desktop checks Kick's own signature, so the relay can't invent or change a follow; missed follows kept for
  24 hours.
- [ ] Verify each source with a real follow on the final desktop build and deploy the gated relay.
  The earlier live staging run predates the account and channel restrictions.
- [ ] Kick through a Streamerz app (code done 2026-12-04; app registered and its client ID pinned 2026-12-05; needs the Worker secret and a real account test): complete the PKCE login and refresh through the Worker's stateless token helper (it adds the client secret and stores nothing), keep tokens in the OS credential store and call Kick directly. Keep the user-configured app as the no-server path. Test consent, a chat send, refresh and disconnect with a real account.

Stream page and live checks:

- [ ] Go live everywhere / End everywhere and the reusable YouTube Live setup ("Prepare next live"):
  designed in `docs/STREAM-PAGE.md`, moved to the next version. YouTube's game and vertical live stay a
  manual step in Studio (no public API; no browser extension for this).
- [ ] Verify a private broadcast on a real YouTube test channel and verify native moderation on a live
  where the connected YouTube account is a chat moderator.
- [ ] Chat viewer counts: per platform in separate panes, combined with a platform breakdown on hover.
- [ ] Owner live acceptance on each platform (`dev/stream-check.mjs` and the list in
  `docs/UNTESTED.md`), deferred at the owner's request. The owner will record the results after testing.
- [ ] 1.10.0: live tests on the real Twitch, Kick and YouTube channels; smoke in English and pt_BR; Windows
  type-check; hidden RSS and idle CPU before and after.
- [ ] MCP: test configured live-service success paths and record
  the required hidden RSS and idle CPU measurements.
- [ ] TikTok gifts: verify gift discovery and matching on a real live, native Windows
  behavior, and hidden Twitch + OBS RSS and idle CPU. Fixture and isolated UI checks are done; disconnected measurements do not establish the connected budget.

TikTok:

- [ ] Send a paced reply on umananaai's live with the extension and check TikTok shows it (needs a live).
- [ ] Optional, after the owner provides a consenting test TikTok account: validate signed-in chat sends and LIVE
  center pages over CDP for 30 minutes. Only if that passes, add an opt-in Chromium "direct" backend behind the same
  bridge API (about 7 to 9 days), with the extension kept as the fallback.

Spotify and music:

- [ ] Spotify keeps "your own Spotify app": Spotify's development mode allows 5 users per app and needs
  the owner's Premium, so a built-in client ID can't serve everyone. A guided setup is next.
- [ ] Live tests: Pear Desktop (needs Allow in Pear Desktop), Streamlabs sign-in (needs the Streamerz API
  deployed with the app's secret and the app verified by Streamlabs).
- [ ] Expand Spotify triggers and sub-actions, with Spotify under Integrations and countdown actions
  under Core/Timers. On Windows, read local Spotify media sessions without an API login and make the
  local-only limitations clear. API-dependent operations require an authorized account.

### Chat

- [x] Show up to two previews of trusted links in Chat and in recent messages on the user card.
  Choose sites in Chat options. See [Chat](docs/CHAT.md#link-previews).

### Moderation

`docs/MODERATION-FEASIBILITY.md` has what each platform allows. Later, in a version of its own: Add Moderator and Remove
Moderator on TikTok, captured from TikTok's own request on the user's live and tried only on a second test account.

- [ ] Verify Twitch and YouTube moderation in signed-in moderator tabs on live test channels.
- [ ] Add Kick moderation actions and available activity, and investigate authenticated access to its dashboard lists and settings.
- [ ] Verify TikTok's authenticated LIVE moderation lists and actions, and integrate the verified capabilities through the browser bridge. Mute, unmute and block are integrated (endpoints read from TikTok's web bundle: `/webcast/room/silence/`, `/webcast/room/unsilence/`, `/webcast/room/kick/user/`, rights from `/webcast/user/` `user_attr`); left: a live test on a moderated live, and the lists.
- [ ] Build the moderation workspace with shared controls, verify narrow and wide screenshots, test MCP and real services where available, and record results.

### Overlays, sounds and voices

- [x] Floating chat for 1.17.0. Show existing Chat messages and events above other windows
  in a separate process. Lock it to pass clicks through. Control it from Chat, the tray,
  a shortcut, actions and MCP. See [Floating chat](docs/FLOATING.md).
- [x] Floating windows for 1.17.0: as many as the user wants, each with its own place and content (chat, any alerts and
  events, an overlay, any web page with their own CSS, text), every setting open, by page, actions and MCP.
- [ ] Check floating chat on physical Windows displays with different scaling and graphics
  adapters, capture exclusion and sleep. Check GNOME's XWayland fallback on a real session.

- [ ] Move the existing Song requests (Spotify) action builder from `src/templates/songs.rs` to
  bundled files last, as the other examples. Its queue display is already bundled.
- [ ] Templates and overlays, last checks: full smoke, `dev/test-overlays.mjs`, hidden RSS and idle CPU before and after, Windows check.
- [ ] Duplicate an overlay (name prompt, copies files and settings).
- [ ] Edit an overlay's text files in the Code tab (Open Folder stays).
- [ ] Author setting declarations and saved test sequences in the window, as `overlay_save` can.
- [ ] Media: video thumbnails, drop to add, font samples, a grid view and a playback device.
- [ ] Check the editor at both widths. Start with Transparent and Fit, keep Test and its destination
  beside the preview, and confirm live editing. Check OBS snapshot and page reload separately.
- [ ] Verify group menus, saved folds, column dragging and hidden columns on Commands, Timers,
  Rewards and Overlays, and saved folds in Actions.
- [ ] Overlay editor, sounds and voices, last checks: unit tests, scenarios, the smoke in English and pt_BR, real sounds and voices on Windows
  and Linux, the alert box in OBS, hidden RSS and idle CPU before and after (and after a voice is
  unloaded), Windows check. Linux checks, en_US and pt_BR smoke, live Piper/Kokoro/Pocket/unload checks
  and Windows type-check are done; native Windows runtime, connected Twitch + OBS RSS/CPU comparison and
  OBS live alert box check remain before closing the version.

Data and controls for pages:

- [ ] Read-only data: stream state (live, uptime, title, category, who can send), polls and predictions,
  pinned messages, recent alerts (last follower, sub, tip), the current OBS scene and outputs, credits with
  every platform, global and user global variables.
- [ ] Page controls: countdown pause, add and reset; `streamerz.off` and the connection state; the voice
  list and speech start and end; an atomic increment for counters; running another group's action with its
  results (opt-in permission); chat moderation and real replies from docks.
- [ ] OBS and examples: per-page OBS options (route audio to OBS, refresh when the scene shows, so
  Starting soon counts from when it's shown); Now playing from any media player; file and sound columns in
  list settings; Subathon and Top gifters for Kick, YouTube, TikTok and more donation services, with live
  controls.

Overlays made by an assistant:

- [ ] Animation: timed scenarios stored in the overlay and `overlay_frames` (one contact sheet of frames at
  set times with movement numbers), checks for broken text (`[object Object]`), long names (`set:edge`),
  and the page's CPU, frame rate and memory.
- [ ] Reproduce a screenshot: `overlay_reference` keeps the image and a plan of elements with a confidence
  each, `overlay_compare` scores each element, the assistant iterates until the score stops improving.
- [ ] Assets: pinned local copies of three.js and Lottie, downloaded fonts, frames from the user's video
  or GIF; undo for an assistant's edits (a small history per overlay).

### MCP

- [ ] Reach: MCP works with the WebSocket password on; `status` and `log` without dev mode; a catalog tool
  (OBS scenes, sources and outputs, rewards, MIDI devices, sound devices, voices, gifts, categories); retry a
  server and dismiss an error; TikTok stream state; disabled plugins and their load errors in `list_plugins`;
  list countdowns; set the default voice and its settings; `import_actions` takes the exported text.
- [ ] State: Accounts read with names, login expiry and missing scopes; Spotify, DonorDrive and the servers
  in `core_status`; the stored OBS failure reason in `automation_warnings` and `obs_preflight`; more
  `core_read` domains (stream, moderation, rewards, overlays, sounds); log lines with time and level filter.
- [ ] Replies: `add_template` returns what it made; `action_history` has args; `inject_chat` returns the
  line's seq; `chat_out` entries say when a real send would fail; `set_channel` says Connect is next.
- [ ] Testing: `run_subaction` takes args and a group; `overlay_shot` takes events and topics;
  `overlay_test` warns when no open page listens; `list_triggers` and `list_subactions` match plain words
  and say what's available; `describe` includes widgets.
- [ ] Live: an optional wait on connect and other accepted actions; an event feed instead of polling;
  requests handled side by side so a waiting sub-action doesn't block `answer_prompt`.
- [ ] Make every core operation accessible through MCP and test access without a window.
- [ ] MCP and the core expose every account operation (status, back up, restore, packs).

### The window

- [ ] Finish shared keyboard behavior in dialogs, selectors and JSON editing.
- [ ] Check every page on Windows (native, or under Wine with `dev/windows.sh smoke`).
- [ ] Verify migrated and development logins with the real keyring, and test the workflow on Windows.

The 1.7.1 review's phases are built; these boxes are their final checks:

- [ ] 1.7.1 phase A: shared controls, Chat, command creation, dialogs and empty states.
  Chat's empty state with its setup and history, command and reply first, one dialog footer, empty lists that create, the
  toolbars' order.
- [ ] 1.7.1 phase B: Accounts, overlays, action authoring/results, health, timers and templates.
  Accounts' setup, the overlay server and Add to OBS, picking a type and its fields in one dialog, the last test beside
  Test, health and its last error, timers linked to actions, template platforms and Save draft.
- [ ] Investigate extension installation, connection, pairing and version detection; expose reliable
  evidence and actionable guidance without confusing an unavailable check with a missing extension.
- [ ] 1.7.1 phase C: settings, localization, responsive controls and recovery.
  Settings on their page, translated labels, columns by priority, Restore saying what it does.
- [ ] Verify the three phases with regression tests, narrow/wide UI screenshots, platform checks and hidden
  memory/CPU measurements. Record commands, results and unavailable checks in `docs/TESTING.md`.

### Memory and storage

- [ ] Measure Memory Saver with First Words under sustained 1,000 messages/second and a 25,000-message
  burst, verify restart and file preservation, and document the remaining obstacles to a 100 MB ceiling.
  [Current measurements](docs/PERFORMANCE.md); long interactive image and card testing remains.
- [ ] Reduce the remaining processing and full-snapshot write volume. The sustained 60,000-message
  test delivers 1,000 messages/second with stable RAM, but uses 37.08% of one core and issues about
  6 GB of logical writes. Do not weaken save guarantees or drop events to hide this cost.
  Since 1.16.0 a save adds only what changed; this test wasn't run again.
- [ ] Agree indexed disk storage and migration, then load historical Community records on demand.
  Compare compression, CPU, allocated disk space and RAM before selecting the format.
- [ ] Bound image pipeline bytes and pending work, review other cache lifetimes, and verify reclamation
  after expiration, hide, disconnect and cancellation with realistic image and action workloads.

### Setup backup

- [ ] Restore preview: what changes per collection and profile, missing plugins (with the Flatpak command
  when there is one) and fonts, sources needing a camera or window picked, stream keys to paste, an OBS
  older than the backup. Done: collections, profiles, files, user files left alone, missing plugins and
  fonts, an older OBS, waiting for OBS to close and Start OBS. Left: the Flatpak command, camera and
  window picks, stream keys to paste (those come with other computers). A user file with different content is never overwritten (restored files go to
  `Documents/Streamerz/OBS/<collection>`, visible so Snap OBS can read it); a collection with the same name
  comes back as "<name> (restored)". Plugin binaries are never copied.
- [ ] Export as one ZIP (streamed, over 4 GB), paths stored as tokens (`{OBS_CONFIG}`, `{HOME}`,
  `{VIDEOS}`, `{COLLECTION_ASSETS}`) at recorded places, so restore sets values instead of replacing text.
  Collections inside use `./files/...`, so OBS alone can import them after unzipping.
- [ ] Other Linux installs, then Windows and Linux both ways: platform-only sources (PipeWire, xcomposite,
  v4l2 against window, game and dshow capture, Pulse against WASAPI) mapped to the equivalent kind or
  flagged for the user; `global.ini [Locations]` never copied blindly.
- [ ] Secrets (stream keys, OBS's platform tokens, the websocket password) in a separate part: machine
  protected locally, left out of exports unless the user sets a password (then sealed with `ring`).
- [ ] Optional: a snapshot when OBS disconnects.

### Account and website

- [ ] One versioned contract: `GET /api/v1/capabilities` (which helpers are on, which features the
  account has, the oldest supported desktop) read once per need, never polled; golden fixtures shared by
  both repositories' tests. The route and the helper check before a sign-in are done.
- [ ] "Open in Streamerz" from the website (templates, overlays, packs) through the paired device,
  never through a local port the page can reach.
- [ ] Present live setup backups and AI overlays once they work.
- [ ] Test a fresh Linux install against the staging Account Hub, GoTrue and Worker: sign in, back up, restore on another install, import a granted pack and render it in OBS, then revoke one install. Windows runs the Wine smoke until real Windows hardware is available (not a release blocker).

### Extensions, if agreed

- [ ] Read an `extension.json` and draw its forms and pickers without a new Streamerz.
- [ ] Let local programs register triggers and sub-actions over the WebSocket.
- [ ] Starter templates for Python, Node.js and Rhai.

## Open points

Ask first, when the work starts.

- Points: its sub-actions are new in Streamer.bot 1.1.0, unreleased (1.0.7 is the latest). When it's out,
  read the type codes and the point definitions' format from it, then add them.

- Cron trigger: new in Streamer.bot 1.1.0. When the real Streamer.bot is updated, read its type code and
  fields from the metadata, then add it (and a small cron parser).
- OpenSSL costs ~1.9 MB of hidden RSS on Linux (mapped at start, even unused). If that matters, ask
  about rustls or loading TLS lazily.
- Imports of old export versions (v3/v10: sub-actions under `actions`, random groups in
  `actionGroups`) need upgrading to the v24 shape. Check how Streamer.bot upgrades them, and ask.
- User globals grow inside the one settings file. If it gets big, ask before splitting it.
- Kick's Pusher app key and chatroom id lookup (kick.com's v2 channel endpoint may sit behind
  Cloudflare). Check, and fall back to the official API ids.
- Integrations whose only transport is Streamer.bot's website relay.

Known and left: with several Streamer.bot Remote instances, a wildcard Wait for Signal can take a queued signal out of
arrival order. The original Windows UI shutdown (1.10.2) remains undiagnosed. Investigate if it recurs with an exit status
or a panic report.

## Released versions

The dates are the tags'. Everything in each one is in its [release notes](https://github.com/PedroZamecki/streamerz/releases).

- **0.1.0 to 0.50.1** (2026-10-11 to 27): the phases `COVERAGE.md` is ordered by. 1 scaffold, 2 data model, 3 engine, 4 servers,
  5 editor, 6 to 8 Twitch, 9 OBS Studio, 10 Kick, 11 YouTube, 12 Streamlabs Desktop, 13 donations and shops, 14 webhooks and
  remote, 15 inputs and MIDI, 16 decks and overlays, 17 files and processes, 18 to 44 accounts, chat, TikTok, emotes, MCP,
  quotes and credits, and the first look.
- **1.0.0** (2026-10-28): the first full version.
- **1.1.0** (2026-10-29): logs by level, crash reports, backups, user cards, TikTok without a webview, polls.
- **1.2.0** (2026-10-31): chat without a login, roles, slash commands, the reference and the scenarios.
- **1.3.0** (2026-11-01): Community in packed records and Memory Saver.
- **1.4.0** (2026-11-04): groups with settings and files, overlays served to OBS, Spotify and song requests, the subathon, the
  page for AI agents.
- **1.5.0 and 1.5.1** (2026-11-05 and 06): sending on TikTok through the browser extension.
- **1.6.0** (2026-11-08): review and cleanup, protected updates, the TikTok extension on Firefox.
- **1.7.0** (2026-11-13): the window it has today, the Stream page, shareable templates and 19 overlays, OBS outputs, TikTok gifts
  by picture, Linux packages with their own repositories.
- **1.8.0** (2026-11-14): the UI and UX review.
- **1.9.0** (2026-11-16): the Stream page read and changed on the real platforms, the moderation workspace, one kind of error
  everywhere.
- **1.10.0** (2026-11-25): the overlay editor, sounds and voices, many new sub-actions, the Rewards page.
- **1.10.1 and 1.10.2** (2026-11-26 and 12-04): bugs found by two audits.
- **1.11.0** (2026-12-05): the Streamerz account, signed packs, the desktop's own colours, a window that sleeps.
- **1.12.0** (2026-12-08): moderation rules, moderating TikTok, reading TikTok three ways, a much lighter window.
- **1.13.0** (2026-12-08): creating YouTube broadcasts.
- **1.14.0** (2026-12-13): Accounts and Integrations again, Quick Configure, Templates, Pear Desktop.
- **1.15.0** (2026-12-14): local setup backups, sources for Kick follows, the website's new look.
- **1.16.0** (2026-12-24): Ask AI, OBS's own picture and transitions, add-ons and modules, films, recovery everywhere, overlays
  drawn by hand, AI steps.
- **1.17.0** (2026-12-27): everything cleaned, lighter and faster, floating windows of any content, face filters,
  four more overlay looks with sounds of their own.

# Use Streamerz through MCP

Register the Streamerz executable with the argument `--mcp` in your client's MCP
configuration, or use the app's MCP page. Set `STREAMERZ_URL` to the running
instance's WebSocket address when needed. Development instances normally use
`ws://127.0.0.1:8090/`; the shipped default is port 8080. The MCP process itself
opens no window and connects only when a tool needs the running app.

Call `guide` without a name to list the user guides and reference index. `CHAT`
opens the quick guide, and `docs/CHAT` opens the detailed guide. Use
`reference/README` for the reference index.

## Quick setup and high-level tools

Start with `setup_overview` to see accounts, OBS Studio, music, donations and
overlay readiness in one read-only call, and run `doctor` after changes to
verify everything is healthy. For common automations, prefer the high-level
helpers over hand-building raw action JSON: `create_chat_command`,
`create_simple_automation`, `patch_entity` and `configure_obs_quickstart`. The
MCP server also advertises starter prompts (`prompts/list`) and read-only
guide/status resources (`resources/list`), and Quick Configure -> Set up with AI
can optionally install the bundled Streamerz setup skill for supported
assistants.

## Build and test an action

1. Call `list_templates` first. A template may already cover the task.
2. Find types with `list_triggers` and `list_subactions`, then call `describe`
   for their fields, `formState` (`form`, `no_settings` or `json`), `available`
   status and a ready item. `docs` gives examples and requirements; `docs_search`
   finds reference pages by words.
3. Call `new_action`, fill its triggers and subActions, and test it with
   `run_scenario` or `preview_gift_trigger`. Call `guide` with name `scenarios`
   for the scenario format. These tools work without a running app or account.
4. Use `save` to install the action. Use `get` before editing an existing item:
   `save` replaces the whole item with the same id. Keep the returned saved id.
5. On a dev instance, use `fire_trigger` or `inject_chat` to test the installed
   configuration, and `action_history` to inspect observed step outcomes. Their
   chat output is captured. They wait briefly for actions; delayed work may
   finish later. `chat_out` drains remaining captured messages.

## Inspect and change a running instance

`get` reads actions, commands, timers, user groups, queues, globals, file watchers
and tails, WebSocket clients and servers, and OBS Studio and Streamlabs Desktop
connections. Get a global by row ID from `core_view globals`. `get`, `entity_form`
and `entity_draft` mask credentials. When saving an existing item, leaving a secret
masked or omitting it keeps the stored value. `action_history` returns recent action
runs with their observed `executionStatus`.
Action groups have
separate tools for membership, metadata, variables, icons, files and export.
`export_actions` and `export_group` return both an export object and an import
string. Pass the object to `import_actions`. Imports containing programs require
review before setting `allowPrograms`. A whole group with its pages and files is shared as one
`.streamerz` file: `template_check`, `template_export`, `template_inspect` and `template_import`
(see `docs/OVERLAYS.md`).

`connectors` reports OBS and Spotify availability without secrets. Spotify tools
require an enabled, signed-in integration, except `spotify_local`, which reads a
Windows media session. OBS requests and Spotify playback and queue controls act
on real applications, including in dev mode. Disabled integrations remain off.

Use `core_status` for current connection health in normal mode. `core_view` shows
the window's models, including `accounts`, `stream_apps`, `servers` and `spotify`.
To change a read channel, use `search_channels`, then call `core_action` in the
`accounts` domain with `<platform>.set_channel` and pass the handle as `itemId`.
Use `<platform>.own_channel` for the signed-in account's channel. The
`<platform>.channel` action returns the channel finder model. Twitch also supports
`twitch.more_permissions`. Check `prompts` for pending user steps. You can cancel a
Twitch device login wait with `answer_prompt`. Its device code appears in the window.

The Streamerz account card uses the same `accounts` domain. Use `cloud.login` to
open browser approval, `cloud.status` to resume or refresh a session, and
`cloud.logout` to sign out. `cloud.backup` asks before uploading the desktop
preferences. `cloud.snapshots` and `cloud.packs` load the rows whose buttons use
`cloud.restore:<id>` and `cloud.install:<id>`. These operations ask for confirmation.
Browser approval links, pairing codes and credentials stay out of MCP replies.

Two account-free paths work the same way. On the `backups` domain, `folder.backup`
and `folder.restore` write and read portable preferences in a folder the user picks
(`folder.change` picks another). On the `overlays` domain, `cloud.free_packs` lists the
free packs served as signed static files and installs the chosen one after checking
its signature. All of them ask first through `prompts`.

`connection` with `action: "refresh"` reads OBS Studio or Streamlabs Desktop
connection state. Omit `itemId` to read all connections of that kind. Connect and
disconnect require an existing connection.

`sounds` lists what Streamerz plays now, including each sound's `positionMs` and
`durationMs`, the outputs and the master volume. It can pause, resume or turn
down sounds by name. `sound_play` returns `soundId` and `durationMs`. `sound_stop`
stops playback. These tools use this computer's real
speakers and fire no trigger (see `docs/SOUNDS.md`). The Sounds page (Playing, Library, Board, Voices,
Find voices, Output) is `core_view` and `core_action` with the domain `sounds`. `speak` says a text with
an installed system, neural or custom voice, in turn with the other speeches, and stops, clears, pauses or
turns speech off. `voices` lists installed voices, the built-in neural catalog, custom voices and neural
engine state (and supports `unload`, `sample`, `cancel` and `record_mic`); `voice_install` and
`voice_remove` install or delete the neural engine or a voice model (ask the user before downloading);
`voice_mix` creates Kokoro voice mixes, Pocket TTS voice clones (with `consent: true`) and effect voices
(echo, radio, robot). See `docs/VOICES.md`.

An overlay's own page is `core_view overlays` with `view: {"overlay": "<group>:<file>", "overlayTab":
"settings|test|media|live|alerts|code"}`; its forms and buttons go through `entity_form`, `edit_entity`
and `core_action` as the window's do. `overlay_draft` reads and changes the editor's unsaved settings,
`overlay_control` reads and sets an overlay's live controls (and gives the address of their dock), and
the Alerts tab of an alert box is the `alerts` tab of that view.

`agents` discovers clients. `agent_setup` changes the selected client's config;
ask the user before changing another program. `tiktok_bridge` status is read-only.
Retry refreshes the connected extension's sign-in and sending state. Login asks
the paired browser to sign in to TikTok. Install and remove affect the user's
browser setup. `tiktok_gifts` reads
the connected TikTok room's discovered gift catalog (and refreshes it through the
browser account when `refresh: true` is passed).

## Modules and add-ons

`modules` lists the platforms, stream apps and services with whether each is on, connected and used by an action;
with `module` and `on` it turns one on or off. Turning off one in use asks the user in the window first.
`addons` lists the parts with a release of their own (the browser extension, the OBS module), checks for new
versions and installs them. `cancel` stops a download. Placing files in OBS always asks the user. The Add-ons page
is the `addons` domain of `core_view`, with the voices too.

## Development and failures

Start the app with `STREAMERZ_DEV=1` for `status`, `log`, `fire_trigger`,
`inject_chat`, `chat_out`, `ui`, `obs_request` and `platform_api`. Offline scenario and
gift-filter preview tests need no dev flag. A normal instance does not expose
these development requests.

`platform_api` makes one Twitch Helix, Kick or YouTube Data API call through the
running client and its login, and returns the answer as the platform gave it.
Use it to check what a page shows against what the platform says (the Stream page's
`dev/stream-check.mjs` does) without copying a token. A GET only reads, but a YouTube
read costs 1 unit of the channel's daily quota; any other method changes the real
channel.

The MCP bridge does not authenticate WebSocket sessions. Use a separate local dev
instance with authentication off. An unavailable service or bad tool argument
returns `isError: true` with a reason. A failed scenario returns `passed: false`
and its failures. Tool arguments are checked before requests reach the app.
Most requests allow 10 seconds for a reply. Channel search allows 60 seconds.
OBS outputs, TikTok login and gift refresh allow 50 seconds. Template import or
inspection, sub-actions, OBS requests and `obs_layout` allow 35 seconds; `obs_stage_shot` allows 75
seconds plus its wait. After a timeout, a
dropped connection or an authentication challenge, the next call reconnects.
A timed-out mutation may have completed. Read its state before retrying it.

Run `python3 dev/mcp_smoke.py target/debug/Streamerz` to exercise every advertised
tool through stdio on a separate dev instance at `DISPLAY=:99`. It uses scratch
settings and no account credentials. Live OBS, Spotify and platform success paths
still need a configured service. Run `cargo test mcp::tests` for schema, dispatch
and protocol regressions.

## Pictures

Tools that make a picture give it in the answer as MCP image content (`type: "image"`, base64), after
the JSON text, so an assistant that can't open files still sees it. The JSON keeps the full-size file's
`path`. `overlay_shot` and `obs_stage_shot` scale the picture down in the browser to 1280 pixels on its
longest side, as a PNG (a JPEG at quality 80 when the PNG would pass about 2 MB and the background is
not transparent); `inline: false` leaves it out. The dev `ui shot PATH` gives its PNG when the file is
under 2 MB. Streamerz has no image code of its own for this: the headless browser does the scaling.

## OBS layout and stage pictures

`obs_layout({scene?, filters?, connectionId?})` reads a scene of the connected OBS (default: the
program scene) without any picture: the canvas and output size, fps, the scene names, program and
preview scene, and every item bottom first. An item has its `id`, `name`, OBS `kind`, `category`,
`private`, `visible`, `locked`, `blend`, the native `sourceWidth` and `sourceHeight`, the transform as
OBS gives it, and what Streamerz works out from it: `frame` (the box before rotation, its turning point,
rotation and flips), `corners` after rotation, `content` (where the cropped source sits inside bounds)
and `crop`. Filters come as `{name, kind, enabled}` (`filters: false` skips them). Groups and scenes
inside the scene list their own `items` (four levels at most, a scene inside itself once).

Categories: `camera`, `game`, `screen`, `window`, `media`, `image`, `text`, `browser`, `overlay` (a
Streamerz overlay page, with its `overlay` name and file), `color`, `scene`, `group`, `audio` and
`other`. A kind Streamerz doesn't know is `other` and private. Only browser and colour sources have their
settings read: a capture's, camera's, media's or image's settings (window titles, device names, file
paths) never are, and another site's browser source keeps only its `host`.

`obs_stage_shot({scene?, pattern?, outline?, test?, waitMs?, path?, inline?, connectionId?})` draws the
scene from that layout alone at the canvas size, in the same headless browser `overlay_shot` uses, and
gives a PNG. Cameras are a grey card with a head-and-shoulders silhouette; game, screen and window
captures and unknown kinds a labelled test pattern (`pattern`: `busy` colour bars over a checker, `dark`
or `bright` for the worst case behind light or dark text); media and images a hatched box; other sites'
browser sources a box with their host; colour sources their colour; text a light bar. Streamerz overlays
are the real pages, in place, and `test` sends them rounds of made-up data before the picture.
`outline: true` draws every item's box and name on top. The answer lists the overlays drawn and what
is only `approximated` (enabled filters, blend modes).

Neither tool asks OBS for a picture: no `GetSourceScreenshot` or `SaveSourceScreenshot` is sent, and
tests prove it against a fake OBS. The dev `obs_request` refuses both, and the dev `ui shot` draws the
overlay editor's preview without OBS's still of the scene. The wire requests are `StreamerzObsLayout`
and `StreamerzObsStage`, with the same fields; they work outside dev mode.

## OBS stream outputs

`obs_outputs({connectionId?})` discovers stream destinations on an already connected OBS instance.
With several connections, pass `connectionId`. The reply has `outputs`, `canvases` and `capabilities`.
An output has an opaque `id`, `source`, `name`, nullable `active` and `reconnecting`, `controllable`,
optional `platform` and `platformSource`, and any `limitation`. A `name_hint` platform is a guess from
its name, not a verified destination. Recordings and virtual cameras are excluded.

`obs_outputs_control({connectionId?, op: "start" | "stop", outputs: [id, ...]})` acts on exactly those
IDs. It rediscovers first, rejects missing or ambiguous selections before changing anything and returns
one result per destination. `requested` means the plugin queued the command, not that the destination
is live. Read `obs_outputs` again to inspect actual state. `unchanged` means it already had the requested
state. A selected main stream is started and confirmed first, and stopped last. If it is reconnecting,
Streamerz waits for its existing reconnection instead of sending another start request. If starting it fails,
additional starts are skipped. A main stream that was not selected is never started implicitly.

The wire request is `StreamerzOutputs`, with `op: "list" | "start" | "stop"`, `connectionId` and
`outputs`. It uses the normal connection authentication and works outside dev mode. Discovery does
not enable an integration, open another socket, read plugin configuration files or keep a polling task.
Timeouts exist only for in-flight requests and waiting for a selected main stream's start event.

Supported adapters:

- Stock OBS: main stream and its service; canvas enumeration when supported by obs-websocket.
- Aitum Stream Suite: configured stream outputs, actual state and its canvases.
- Aitum Multistream: configured horizontal and vertical outputs; state is read from matching runtime outputs
  and confirmed start/stop events. The plugin frees an output when it stops, so one OBS doesn't list is
  stopped, unless a live output nobody claims may be it. Live ones are stopped by OBS itself, not by the
  plugin's button. Event state is discarded on disconnect and profile/scene collection changes. Names must
  be unique, including across canvases.
- Aitum Vertical: the first matching canvas's stream group. Starting it starts all enabled destinations
  on that canvas. Its API does not enumerate individual dormant destinations.
  This aggregate control is omitted when Multistream already lists its vertical destinations.
- Multi-RTMP websocket fork (`sorayuki.multi_rtmp`): targets by ID. The upstream plugin without that
  vendor API cannot enumerate dormant configured targets through obs-websocket.
- Other plugins: instantiated service outputs exposed by OBS. Potential duplicate runtime outputs
  alongside a supported plugin are read-only; use the plugin destination's control.

Plugin APIs do not consistently expose platform/server or encoder dependency metadata. Streamerz
reports this gap instead of inferring a confirmed platform or starting an unselected main stream.
Streamlabs Desktop output adapters are not included in these OBS tools.

Protocol references: [obs-websocket](https://github.com/obsproject/obs-websocket/blob/master/docs/generated/protocol.md),
[Aitum Stream Suite](https://github.com/Aitum/obs-aitum-stream-suite/blob/main/src/utils/obs-websocket.cpp),
[Aitum Multistream](https://github.com/Aitum/obs-aitum-multistream/blob/main/multistream.cpp),
[Aitum Vertical](https://github.com/Aitum/obs-vertical-canvas/blob/master/vertical-canvas.cpp),
[Multi-RTMP websocket fork](https://github.com/davidcool/obs-multi-rtmp-websocket-support/tree/pr-obs-websocket).

The Stream card forms (`stream_info.twitch` and `stream_info.youtube`) expose the platform-specific
options through `entity_form` and `edit_entity`. YouTube category and privacy also appear in
`stream_info`. Use the field indexes and choices returned by the form. Twitch content labels are
booleans; omitted fields keep their current values. The dev `ui` command `form KIND` opens a real core
form on the current sections page, allowing offline layout checks without connecting an account.

## Stream Studio, Overlay Studio and Assistant context (1.16.0)

- `catalog`: searches pages, actions, commands, connections, overlays and quick tools (the same index
  as the `Ctrl+K` Command Palette).
- `recipes`: ready-made jobs with their steps (a whole look, alerts, a chat box, a command, song requests, a
  check before going live...). Without arguments it lists them; with `id` it gives one with its steps.
  When one matches the request, follow it. See [ASK-AI.md](ASK-AI.md).
- `ai_services`: the AI services that the Ask AI step can ask, with the streamer's own key or on this computer: list them with
  their limits and what they used, add, change, test or delete one. A key is never read or set here: the streamer types it
  in **AI & MCP**, **AI Services**.
- `ai_context`: returns the redacted page/app summary prepared for [Ask AI](ASK-AI.md). Secrets,
  credentials, file paths and OBS captures are excluded by design.
- `stream_studio`: reads the connected OBS Studio state for Stream Studio (horizontal and Aitum Vertical
  canvases, scenes, layers, audio mixer, multistream destinations, Plugin Doctor checks and cutout wizard
  state) without capturing OBS frames.
- `obs_lighter`: `check` (what can make OBS lighter: overlay pages nothing changes as a looping film or a
  picture, and settings that cost for nothing), `list`, `apply` and `undo` with `ids`, `again` (a film whose
  overlay changed since) and `stop`. `check` changes nothing in OBS. A film can have a `sound`. Refused while OBS
  is live or recording. The recipe `lighter` has the steps.
- `obs_transitions`: `list` (the transitions, the one in use, its time and each scene's own), `use`, `duration`,
  `scene` (one scene's own), `set` (settings of one), `remove`, `preview` and `stinger`. A stinger comes from a
  style with colours, words, a picture and a sound, or from a page of your own in `html`. `preview` answers with
  its frames as a picture and `coveredAtCut`, and needs no OBS. `set`, `remove` and `stinger` need the Streamerz
  module to add or remove a transition; without it a stinger's file is made and an existing stinger takes it.
  With a vertical canvas `list` has `vertical`, and all of these keep it in step while its `follows` is true
  (`stream_action` `studio.preview` with `verticalTransitions` false keeps the two apart); `canvas` `vertical` is
  for that one alone. The recipe `transitions` has the steps.
- `stream_action`: executes validated Stream Studio mutations (scene switch, layer visibility/lock/order,
  audio mute/volume, output start/stop, cutout wizard steps) using idempotent `requestId` tokens.
  Read `stream_studio` first. Use its connectionId, generation and revision. Inspect the target
  canvasId and sceneId before writing. `scene.create` inspects a new scene on that canvas.
  `scene.inspect` takes the scene itemId and canvasId, leaving the other canvas and both outputs alone.
  Reuse an input with `layer.create` and kind `existing`, then crop the copy with `layer.transform`
  using op `patch` and cropLeft, cropTop, cropRight and cropBottom in source pixels. `layer.create`
  accepts the options under `studio.create`. For `filter.create`, pass the layer ID as itemId
  and include name and a preset ID from `studio.filterPresets` in value. Refresh before toggling
  `filter.enabled` with the new filter ID. A source filter affects all scenes sharing that source.
  `layer.edit` updates source content by kind. `layer.rename` renames the shared input.
  `layer.duplicate` adds an item referencing that input. `scene.rename` takes a new name.
  Ask before using `confirm: true` for `layer.remove`, `scene.remove` or `filter.remove`.
  Removing the last item can remove the input. Filters take a sourceId and a filter itemId.
  `scene.link` takes a main scene itemId, vertical canvasId and verticalId. Pass null for
  verticalId to unlink. Links follow program changes while connected, even with Stream closed.
  With the module and Aitum Vertical, OBS stores the link and switches independently.
  Otherwise Streamerz stores it by UUID. To transfer a local pair, check `studio.module.adopt`
  and use `scene.link` with that pair and `adopt: true`. A conflict keeps the local pair.
- Inspect `studio.module` for setup and loaded capabilities. Use `doctor.module` to check disk
  even offline. After consent, `doctor.install` opens a private review in the Streamerz window.
  Leave restarting OBS to the user when outputs are idle. Verify with `doctor.check` on reconnect.
- For a live HUD, inspect the scene containing the master to obtain its size. Call
  `cutout.begin` with sourceId, canvasId and sceneId. Use the draftId as itemId and its revision
  for `cutout.update` with changes.regionPreset set to `champion`, `abilities` or `hotbar`.
  Adjust the region to the actual HUD scale. Check the carrier, mask, warnings and live state from
  `cutout.plan`. Only after review, use the returned revision and planId for `cutout.apply`.
  Keep the receiptId for undo. Source Clone and Advanced Masks let the user adjust a live copy in OBS.
- `studio.profile` in `stream_action` samples OBS sources and filters on request.
  See [the Streamerz module for OBS](OBS-MODULE.md) for installation and timing limits.
- `overlay_add_to_obs` accepts connectionId, scene name and the vertical canvasUuid where applicable.
  A missing explicit destination fails. Omitting all destination fields targets the program scene.
  For independent chat, alerts and frame sources, install the `studio` example and select a page
  and its declared style in `layer.create`. Reuse each input across layouts when the content matches.
  Check long names, overlapping alerts, face clearance, contrast and HUD visibility at both sizes.
  A schematic preview alone cannot tell whether a real game element is covered.
- `overlay_look`: My look, the streamer's name, socials, colours and fonts that every overlay follows, and the fonts that come with Streamerz.
- `overlay_art`: searches free pictures (public domain and CC0, from Openverse and the Cleveland Museum of Art, on one numbered picture), puts one into an overlay, cut out of its paper if asked, and brings any font of Google Fonts, with their credits.
- `overlay_palette`: extracts dominant brand colors from an image or returns WCAG 2.2 contrast ratios and
  built-in palette presets.
- `overlay_generate`: creates a new overlay from one of the 8 built-in templates (16:9 or 9:16) with
  chosen palette colors and settings.
- `overlay_duplicate`: clones an existing overlay (including unsaved inline code drafts) under a new name.
- `overlay_history`: lists, previews or restores bounded per-overlay checkpoints (up to 10 checkpoints per
  overlay within a shared 4 MiB undo+redo memory cap).
- `overlay_frames`: renders a timed contact sheet of overlay frames in headless Chromium to check animations,
  text overflow and runtime errors.
- `kick_follows` adds `test_relay` and `forget_relay_secret` for the Custom VPS relay, and `core_action`
  on domain `integrations` exposes `streamlabs.test_alert`, `streamlabs.test_result`,
  `streamlabs.recent_activity` and `streamelements.loyalty_lookup`.

## Follow chat and answer it

`wait_for` (request `StreamerzWait`) sleeps until something happens, so an assistant never has to ask again and again. It
answers as soon as there is something, or empty with `timedOut` after `seconds` (50 at most by default, 55 the longest).
Call it in a loop with the `cursor` of the last answer: what was said in between is there too, once.

```json
{"words": ["botty"], "questions": true, "mentions": true, "gather": 8, "most": 20, "cursor": "..."}
```

The filters run in Streamerz, so what they leave out costs no tokens. `platforms`, `roles`, `users` and `skipUsers` must
all agree. Of `words` (whole words), `questions` and `mentions` (of the streamer's accounts) any one is enough. Commands
and what was sent from Streamerz are left out unless `skipCommands` or `skipOwn` is false. `gather` waits some seconds more
after the first match, to answer several people in one turn, and `least` waits for that many. `others` counts what was left
out.

Answer with `chat`: `{"op": "send", "platform": "twitch", "msgId": "...", "text": "..."}` is a reply to that message.

`events` waits for anything else, as `Subscribe` takes them: `{"Obs": ["SceneChanged"], "Twitch": ["Raid"]}`. A wrong name is
refused. The first call starts listening and nothing is lost for 10 minutes after the last one. `missed` counts what no
longer fit (500 are kept) and `restarted` says that a cursor was too old. The prompt `answer-chat` has the whole job.

To have chat answered with no assistant open, use a template instead: see [Ask an AI](ASK-AI.md).

## Fewer tools for a small model

Every tool's description is read by the model with each question, about 25,000 tokens for all of them. Many clients load
them only when needed. For one that doesn't, start the server with `--mcp --few-tools`: twelve tools, `find_tools`, which
finds the others by what you want to do, and `use_tool`, which calls them. That is about 4,000 tokens.

Every tool says whether it only looks (`readOnlyHint`) and whether it deletes (`destructiveHint`).

## Floating chat

Call `floating_chat` (request `StreamerzFloatingChat`) with no arguments to read the settings.
`window` is null while closed or starting. Once ready it reports the backend and available screens.
The operations `show`, `hide`, `lock`, `unlock` and `center` take no other arguments.
`shot` returns the chat surface alone as a transparent PNG, including while locked.
It never reads the desktop. For example, to place chat on the first screen, send
`{"op":"move","settings":{"screen":"","x":24,"y":80,"width":360,"height":420}}`.

`set` and `move` accept a partial `settings` object. A rejected change leaves the old settings intact.

| Keys | Values |
| --- | --- |
| enabled, locked, newestFirst, events, badges, avatars, timestamps | booleans |
| twitch, youtube, kick, tiktok, hideCommands, hideBots | booleans |
| hidden | names separated by commas |
| screen, x, y | screen name, offsets from its top left. Both offsets at 65535 center the window |
| width, height | 160 to 1600 and 80 to 1600 |
| opacity, textSize, seconds | 0 to 100, 10 to 40 and 1 to 300 |
| look | default, compact, bubble, columns, stacked, cards, retro, desk, terminal or outline |
| links | boolean, cards for links to known sites |
| design | what is changed in the look, see below |
| keyCode, modifierMask | same codes as Hotkeys. The key is 120 (F9) unless set. Zero turns off the lock shortcut |
| content, url, overlay, text | what a window of your own shows (chat, events, text, web or overlay), and which |
| transparent, onlyMessages, channelChat, muted | booleans for a page: no backdrop, only the messages of a known chat while locked, the chat of a channel's address, no sound |
| zoom, reloadSeconds, css, script | 25 to 400, 0 to 86400 (0 is never), your own look and code for a page |
| excludeCapture | boolean, available when `canExcludeCapture` is true on Windows |

The operation `look` shows and unlocks the window and opens its own styling tools. To style it without them, use these.
`options` answers every key of a look with its values, the looks, the platforms, roles and events, and `fonts` the fonts
of this computer. Read `options` first: it is always right for the version that runs.

| Operation | What it does |
| --- | --- |
| style | changes only what `settings` says (`look`, `design`, `textSize`, `opacity`...). `null` takes a change away. Another `look` starts from itself |
| undo, redo | a step back or forward, up to 30, the ones made by hand too |
| reset | the look as it is, without the changes |
| copyLook | takes the look of the window in `from` |
| test | sends made-up lines to this window alone: `count` (1 to 50) different ones, or your own in `lines`, `every` that many milliseconds. The answer says which it shows and which filter hides the others |
| shot | a picture, to see what came of it |

A line of `test` has any of `user`, `platform`, `text`, `role`, `color`, `reply`, `badges`, `kind` (message, follow, gift,
sub, raid...) and `args` for the values of an event: `{"op":"test","lines":[{"user":"Ana","platform":"kick","text":"hi",
"role":"moderator"},{"kind":"gift","platform":"tiktok"}]}`. No chat and no action hears of them.

`design` has only the changes: `{}` is the look as it is. For names on the right in 30% of the width, and messages on the
left in the rest, send
`{"op":"style","settings":{"look":"columns","design":{"nameWidth":30,"name":{"align":"right"},"message":{"align":"left"}}}}`.

| Keys of `design` | Values |
| --- | --- |
| arrange, nameWidth | line, columns or stacked, and 10 to 80 (% for the names' column) |
| order | time, platform, avatar, badges and name, each once |
| hang, tight | booleans: lines after the first start under the words, and no room between messages |
| time, name, message, event, reply | hide, font (a family, or mono), size (6 to 96, 0 follows textSize), bold, italic, underline, caps, color, back, align (left, center, right), outline, outlineColor, after (what follows a name) |
| platform, avatar, badges, emotes | hide, size (8 to 160, 0 follows textSize), square, aside |
| row | fill, border, borderColor, round, padX, padY, gap, fit, align, frame (none, retro or desk) |
| title | back, behind the name when it is over the message |

Colors are `#rrggbb`, `user` for the person's own, or empty for the look's.

## Face filters

`obs_face` does everything the Face filters page does, on the OBS of this computer. See [Face filters](FACE-FILTERS.md).

| op | what it does |
| --- | --- |
| `gallery` | The looks (id, name, group, whether they take a colour), your own ones and the places. With `look`, a picture of it. Needs no OBS. |
| `list` | The cameras and image sources in OBS, and whether the add-on is `ready`, `missing` or waits for a `restart`. |
| `guide`, `write`, `read`, `check`, `render`, `use` | [Looks of your own](FACE-LOOKS.md): the format, keep one with its file, read it back, check it, see it on a mannequin, put it on stream. `write` with `fit` seats a `.glb` or picture as a person has it. |
| `try` | Changes the look in the private preview, when the streamer turned that on. Gives its name, never a picture. |
| `install` | Asks in the window, then puts the add-on in place. The caller can't answer for the person or choose the file. |
| `status` | What is on a camera, the faces seen, and the cost. With `quality` (`automatic`, `fastest`, `lightest`, `glued`) it changes how a face is followed, also with `set` and `add`. |
| `set`, `add` | Puts looks on: in place of all others, or besides them. `look` (or several with commas), `file` or `picture` with its options, or `layers`. `seconds` makes it go by itself. |
| `remove`, `next`, `off` | Takes one off by its `key` or `look`, goes on to the next one (of a `group`), takes all off. |
| `picture` | Any of these on a mannequin, with `turn`, `tilt` and an expression (`doing`). Look at it before putting something on. |
| `art`, `save_look`, `delete_look` | The text a look is made of, and [looks of your own](FACE-LOOKS.md). |

Pictures are always of a mannequin: no answer has a picture, a point or a score of a real face. When an answer is lost,
ask for `status` before asking again, as `next` would go on twice.

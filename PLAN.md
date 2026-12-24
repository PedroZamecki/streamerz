# Streamerz plan

## Version 1.16.0

- [x] Bundle the optional OBS module. Offer reviewed installation and updates in Plugin Doctor,
  back up the previous profiler, recommend a restart and verify the running module on reconnect.
  Transfer local Aitum scene links individually without replacing edits in OBS.

- [x] Separate scene and source lists for both canvases. Add and edit simple inputs, reuse sources,
  confirm removals, and link vertical scenes to main program changes through Streamerz.
- [x] Offer all connected scenes in Add to OBS. Split Studio layers into reusable pages and expose
  style choices, linked scenes and layout checks through MCP.
- [x] Create live HUD copies with Source Clone, Crop and Advanced Masks. Scope apply and undo
  to the chosen canvas. Move overall timing and optional source measurements into Source performance.

- [x] Inspect scenes independently on Main and Aitum Vertical. Add existing sources across canvases by UUID. Compare the two OBS layouts in the README and website.
- [x] Stream page audit. Start in Dual when available, fit by aspect ratio, expose scrollbars and Add, create OBS color filters from Stream and MCP, and give the assistant the selected canvas and filter context.

### Ask AI, simpler and faster

Decided 2026-12-22 with the user.

- [x] One small panel, resizable, with the agent, the model and how hard it thinks beside the message box.
  Another agent goes on with the same chat.
- [x] Three permissions: confirm changes, apply directly, full access. Full access never asks, and only the
  window can give it. "Always allow in this chat" covers one operation.
- [x] Status by colour on the button, and a sound when it finishes, needs an answer or fails (can be off).
- [x] 15 recipes with their steps for the agent, the streamer's own beside them, and `recipes` for any MCP client.
- [x] 17 sounds that come with Streamerz, for overlays, actions and the assistant, drawn by code.
- [x] Faster: the agent loads tools when it needs them (109,000 to 20,000 tokens at the start), text shows as it
  is written, pages are shortened to 32 KB and sent once.
- [x] Builds: our own code isn't optimized in development builds (`docs/TESTING.md`, "Builds without optimization").
- [x] After the user's first try (decided 2026-12-22): exact model versions in a picker like T3 Code's, a line that
  moves and says what the agent does, no `null` or repeated failures in the chat, and tools that can't work here
  aren't offered.
- [x] **OBS does the work.** The preview is OBS's own picture, shared in memory by the module. Vertical links are
  Aitum's own, shown in Aitum's menu too. (`streamerz-obs` 1.1.0)
- [x] **Transitions**: list, pick, per scene, and stingers made from a style or a page (`stinger.rs`, `webm.rs`), by
  hand or by the assistant.
- [x] **Add-ons page**: the OBS module, the browser extension, the voices and Streamerz itself in one place, with
  progress and Cancel.
- [x] **It goes on by itself** (decided 2026-12-23): after a lost connection, a usage limit, a crash or an agent that
  went silent. Chats are on disk now, so closing Streamerz keeps them (before, they were in memory only).
- [x] **Compared with T3 Code's chat** (decided 2026-12-23): messages in line and into the work, questions with answers to
  pick, plan first, one card at the end with undo for each change, `@`, attachments, drafts, going back to a message,
  step details, a column of chats with search, and notifications. Left out: several agents at once, git, terminals,
  schedules, titles made by a model (they cost quota), voice, more MCP servers.
- [x] **Usability audit of every page** (2026-12-23): the Ask AI button docks in the bottom bar, Moderation by platform,
  spans in minutes and hours, no empty columns, the sidebar follows the page, a warning before a template's second copy.
- [x] **AI inside actions** (decided 2026-12-24, "I want the tools for that, not that in specific"): Get Recent Chat (99340),
  Ask AI (99341) and For Each (99342), general steps to combine with all the others, and the template Nice or naughty
  as an example. Only agents that can be kept from every tool (Claude Code, Codex) read what viewers wrote.
- [ ] Later: split the main crate (1.17), tool names in Portuguese.

### Final run: recover by itself, parts kept up to date, only what you use

Decided 2026-12-22. While a stream is live nobody troubleshoots, so the rule is: keep trying quietly, answer
late rather than never, and speak up only when a person has to do something.

- [x] **TikTok link that recovers.** Found in the logs: TikTok renews its login cookie about once an hour, the
  extension took that for a new login and threw its hidden TikTok page away, with any reply in flight.
  - The extension resets only when the cookie's value really changes, keeps the TikTok page through a dropped
    connection to Streamerz (60 s), and replaces it only when the page itself is broken.
  - Requests that change something carry a `key`. The extension runs each key once and keeps its answer, so asking
    again after a lost answer never posts twice. Negotiated as the `once` feature of protocol 2.
  - A connection that comes back with the same TikTok page (`resume`) keeps the account and page details.
- [x] **Chat outbox.** A TikTok message that surely never left waits and goes out when the link is back, for up to
  90 seconds. One whose answer was lost is checked (key, then the chat's own copy) before it is tried again. TikTok's
  own refusals are not retried. Every message ends as sent or with a reason in the chat and the log.
- [x] **Recovery policy** (`core/recover.rs`): one place that says whether a failure is passing or needs the person.
  Passing ones show as "Reconnecting" with no notification; needs-a-person ones say what to do. While live, only the
  second kind may interrupt.
- [x] **Everything recovers** (decided 2026-12-23): it is a rule for every change now (`docs/RECOVERY.md`, "Recovery" in
  `CLAUDE.md`, checked by `core/boundary.rs`). Every part was gone through and the gaps closed: Streamerz starts
  itself again after a crash, servers wait for a port that is taken, hotkeys survive a reload of the desktop, folders
  and MIDI devices may come and go, saves are tried until they work, the song queue is on disk, and Twitch
  follows made during a drop are told after it.
- [x] **Add-ons** (download manager): the OBS module and the browser extension, each with its installed and newest
  version, install and update, and undo for the OBS module. Files come from the part's own GitHub releases, listed in a
  `SHA256SUMS` signed by that part's key, and are checked before they are placed. OBS files are placed only after the
  person agrees and never while mapped by a running OBS.
- [x] **Modules** (`core/modules.rs`): switches for Twitch, YouTube, Kick, TikTok, OBS and the rest, and a first setup step to choose them. One that is off opens nothing, loads
  nothing and leaves the menus, pickers and pages. Actions that use it stay: their other steps run, and the ones that
  need it are skipped with a note. A new profile starts with the platforms and OBS off; older ones keep all of it on.
- [x] **Five repositories, one project**: `streamerz` (desktop), `streamerz-web`, `streamerz-extension`,
  `streamerz-relay` and `streamerz-obs` (the module, moved out of `plugins/obs`). Same rules in each: protected
  `main`, pull request with a `ci-ok` gate, conventional commits, automatic signed releases. Each part's release has a
  `component.json` (version, protocol range, oldest desktop) so the desktop picks the newest one that fits.
- [x] **The Stream page costs OBS almost nothing** (decided 2026-12-23, after it made a real stream lag): with the
  module, OBS hands its finished picture over on the graphics card. Without it the default is 5 screenshots a second;
  the hidden browser that drew a second copy of every overlay only runs when picked. The page watches OBS's late
  frames, slows down and pauses by itself when OBS falls behind, and says so. A missing or old module is said on the
  page, with its button. `dev/stream-cost.py` measures it with a real OBS on the real graphics card.
- [x] **Overlays that never change become films** (decided 2026-12-23, "Make OBS lighter"): Streamerz looks at every overlay
  page OBS shows, and draws the ones nothing can change once, as a film that loops or as a picture, in the same place.
  With the module they are films of our own format, which cost OBS about a tenth of the page and may be see-through;
  without it, H.264. It asks first, everything can be put back, and the assistant offers it after making a look.
- [x] **Transitions on the vertical canvas too**: they follow the main ones, with a tall film for each stinger.
- [x] **What moves by itself never draws the window** (decided 2026-12-23): emotes, previews, meters, the ring of Ask AI
  and OBS's picture go straight to the system's compositor or into their own texture. The rules are in one crate,
  `crates/streamerz-live`, that both renderers ask: Wayland surfaces (small images share one), and textures changed
  in place on X11 and Windows. With nothing to draw, Windows stops listening for the screen's refreshes.
- [x] **Development builds use the add-ons built beside them** (`src/addons/local.rs`), labelled as such, with a switch
  and `STREAMERZ_ADDONS` for the released ones.
- [x] **Performance pass** with measured before and after numbers, trade-offs written down (`docs/PERFORMANCE-1.16.md`).
- [x] **Overlays that look made by a person** (2026-12-24, after "our overlays are really AI-like"): 32 fonts with character come with Streamerz (`core/fonts.rs`, 1 MB, by name on every page); four new sets over one shared kit, two of them made of free old prints (Doodles, Naturalist, Arcana, Tiny Town); new lettering for Matrix, Afterglow and Meadow; **My look**, the streamer's name, socials, two colours and fonts followed by every overlay until one is changed there (`core/look.rs`); the generator's six rounded cards became six materials (poster, comic, arcade, scrapbook, film, deco), the old names still work; `overlay_art` finds free pictures and fonts, cuts them out and credits them; the guide's "Style" and the recipes tell assistants what makes a look generated and what to do instead.
- [x] **League and Minecraft again, by hand** (2026-12-24, after "those overlays are TERRIBLE"): Studio layers 2.0 has no boxes left. League is a carved gilt frame, Venetian velvet and Greek gold coins from two museums (public domain); Minecraft is logs with plants growing on them, chains and signs, drawn in pixels. Sample viewers have made-up names.
- [x] **Outside reviews**: design and architecture, performance, and a last code review.

Each repository releases by itself. `release/1.16.0` here goes with `feat/release-1.16` in `streamerz-web`, TikTok extension 1.7.0 and OBS module 1.1.0; the desktop works with older ones too.

### Faster local builds and test harnesses

- [x] Move leaf modules into workspace crates (`crates/streamerz-common`, `crates/streamerz-schema`), enable incremental `ci-test` builds and Linux split debug info, run scenario files in parallel processes, and add `dev/build-env.sh` plus `dev/check.py --fast --timing`.
- [x] Add `dev/fake_obs.py` (obs-websocket v5 + 8 plugin profiles + privacy sentinel), `dev/verify-contracts.py` (cross-repo extension protocol v2, VPS relay and format-1 Studio contracts), and `dev/test-suite.py` (parallel suite runner and profiler).

### OBS Stream Studio, HUD cutouts and Plugin Doctor

- [x] OBS-style Stream Studio on the Stream page: single compact top bar (`OBS Studio` and `Live Manager` modes), direct-manipulation 16:9 main and 9:16 Aitum Vertical canvas, Scenes & Layers dock, live stereo VU Audio Mixer subscribed only while Stream Studio is visible, Multi-RTMP / Aitum Multistream / Aitum Stream Suite destinations. OBS pictures go to the window alone, never to MCP or external assistants.
- [x] Live preview (decided 2026-12-15: the streamer's own window shows the real picture; censoring is gone): each canvas on screen shows OBS's picture of its scene (`GetSourceScreenshot` through the private renderer pipe, one at a time per canvas, at most 10 a second, at the drawn size up to 1280 px, nothing while the page is hidden), with layers outlined on it, hover and selection as in OBS. The vertical canvas of OBS 31+ and Aitum Vertical 1.6 is read on its own canvas (`canvasUuid` on scene requests only, size from `canvasVideoSettings`, the scene shown from Aitum's `current_scene`), and its scenes switch through Aitum's `switch_scene`. One OBS-style context bar under the stage (Transform, Refresh for browser sources, Play, Pause and Restart for media, Cutout, Filters, Edit overlay, More; zoom, fit and snapping), and failed studio actions as red notifications instead of a card. Tested on OBS 33.0.3, obs-websocket 5.7.6 and Aitum Vertical 1.6.7.
- [x] Quiet in the background (decided 2026-12-15): with the window not focused the Stream page asks OBS for no pictures or meters and says the preview is paused. Arrow-key moves are added up and sent one at a time, each landing on where the layer is now. Test on a Streamerz overlay layer, and Test on the Overlays page, open the overlay first when no page of it is open (overlay server on, its OBS browser sources reloaded, the test sent once a page connects). Inputs without sound (`inputKindCaps`) are not asked for their volume, and OBS's "not available" answers to reads are not logged as errors.
- [x] Drawn view (decided 2026-12-15: no NDI, drawn view by default, low-rate OBS pictures for the rest; since 1.16.0 OBS's own picture is the default): the Stream page draws picture files, texts and colours itself and asks OBS only for pictures of the layers it can't draw (2 a second by default, set for all or per layer, or off). The raw feed (OBS's picture of the whole scene) stays as the other mode, at 1 to 30 a second and three qualities. `studio.preview` sets it from the window and MCP; a source's changed settings (`InputSettingsChanged`) are read again for that source alone.
- [x] Overlays known for sure (decided 2026-12-15): Add to OBS marks the address (`?streamerz=`, from the install's overlay key), so a layer is known as a Streamerz overlay on any host, port or scheme; an unmarked address counts on this computer for an overlay it has, and a page saved to disk by the token inside it. An overlay layer on the Stream page opens its settings and live controls (`overlay:controls:<row>`) in dialogs, without leaving the page.
- [x] Stream renderers and sources (decided 2026-12-16: reuse the overlay preview's browser, placeholders for captures): local videos, local HTML pages and Streamerz overlays are drawn by one muted, hidden browser shared by the visible layers (a second copy of an overlay, `?stage=1`, that sends no chat, writes no value and runs no action); other websites only when turned on. Cameras and other layers it can't draw show one OBS still by default, game, window and screen captures a placeholder card, and any layer can show a picture file chosen for the preview instead (`placeholder`, kept out of the public model). The raw feed takes any rate from 1 to 30 a second. An Add menu (and `scene.create`, `layer.create`) makes scenes, image, video, HTML, web, text, colour and overlay sources, or adds an existing source, in the scene being inspected without putting it on air; a Streamerz overlay layer gets its toggles and buttons in a Quick controls menu (`layer.control`). Tested on OBS 33.0.3 with two game scenes.
- [x] Page errors are red notifications (decided 2026-12-15): what a page's action failed with never pushes the page down with a card; only forms and dialogs keep their error inline.
- [x] Full page overlays (decided 2026-12-15: one page, many widgets): the generator's **Full page** type makes one full-canvas overlay (16:9 or 9:16, one browser source) holding camera frame, chat, alerts, goal, now playing and poll in one style. Each widget has its own settings plus Left, Top, Width and Height, and a `show<Widget>` live control, all set from the Stream page's Settings and Controls; `overlay_generate` takes `type: "page"` and `options.widgets`.
- [x] Guided vertical HUD cutout and source-clone/masking wizard: prefers Exeldro `source-clone` plus `advanced_masks_filter`, falls back cleanly to a helper scene with `crop_filter` and `mask_filter_v2` plus generated RGBA PNG masks, and leaves master source filters untouched.
- [x] OBS Plugin Doctor (3-column table of 8 plugin checks with status, install guidance and fallback explanation) plus `stream_studio` and `stream_action` MCP tools.

### Floating Assistant bubble, Command Palette and expanded MCP

- [x] Opt-in floating draggable Ask AI button and hovering bubble chat popover (off by default with zero background tasks, sockets or allocated state), local CLI/ACP agent adapters, redacted context inspector, human confirmation prompts for state changes, and 3-tab `AI & MCP` page (`Assistant` with embedded workspace, `Agents` with search and default selector, `MCP Server` with live listener status, distinct category filters and tool schema detail pane).
- [x] `Ctrl+K` Command Palette covering pages, actions, connections, overlays and quick tools across the desktop window.
- [x] Expanded MCP server (124 tools): `catalog`, `ai_context`, `stream_studio`, `stream_action`, `overlay_palette`, `overlay_generate`, `overlay_duplicate`, `overlay_history`, `overlay_frames`, plus WebSocket password authentication and `kick_follows` / donation actions.

### Overlay generator, live code editor and web Studio parity

- [x] Brand color extractor, WCAG 2.2 contrast checker, 6 palette presets and 7 templates (16:9 and 9:16) in both desktop Overlays and `streamerz-web` Studio, plus desktop 3-step generator, Duplicate overlay, inline Code tab with compare-and-swap save and bounded undo/redo history (shared 4 MiB cap across undo and redo).

### Integrations, Kick self-hosted relay, platform fixes and standalone extension

- [x] Streamlabs and StreamElements upgrades: verified channel identity, session recent activity, local test-alert pipeline confirmation, StreamElements loyalty lookup and Store Redemption trigger (1206).
- [x] Self-hosted Kick webhook relay (`streamerz-web/vps-relay/`) and desktop Custom VPS relay client with 64 KiB cap, sealed secret storage, local RSA-SHA256 signature verification, event-group selection and `test_relay` verification.
- [x] Platform limit fixes across Twitch, Kick, YouTube and TikTok (message byte/character splits, rate/retry guards and validation).
- [x] Standalone `streamerz-extension` repository (TikTok Bridge 1.6.0, Moderation Bridge 1.2.0, 340 px light/dark status popup in EN and pt-BR), Protocol v2 sync (`dev/sync-extension.py`) and dynamic Firefox `.xpi` release resolver.

### Performance and verification

- [x] Release optimization pass: `Rc<Value>` frame rendering in Stream Studio, dropping idle Studio caches and shrinking buffers on hide-to-tray/disconnect, shared 4 MiB undo+redo cap, and zero background threads or polling when idle.
- [x] Run full local verification, EN and pt-BR UI smokes, 124-tool MCP smoke, Windows `cargo xwin check`, and release hidden RSS/CPU measurements (under 25 MB RSS and 0.00% idle CPU).
- [ ] Verify against live OBS Studio plugins, live platform accounts (Twitch, Kick, YouTube, TikTok, Streamlabs, StreamElements), native Windows execution, release signing, and GitHub Actions CI.

## Version 1.15.0

Both repositories move together: `release/1.15.0` here, `feat/web-redesign-1.15` in streamerz-web (on top of
the unmerged 1.14 OAuth helpers). Web changes ship first, behind flags, and stay backward compatible.

### Fixes from 1.14.0

- [x] On the Stream page, show useful actions on read-only cards and collapse title line breaks.
  When TikTok loses trailing characters, suggest emoji only if two other matching titles agree.
  Label the suggestion and keep it out of saved titles and edits.
- [x] Start alert setup with local tokens, limit sign-in time and retry dropped sockets automatically.
  Keep hosted Streamlabs off during review and StreamElements off pending registration.


- [x] Split long Kick command responses at word boundaries. Send the parts in order,
  link only the first part to a parent message and stop if Kick rejects a part.

- [ ] Kick follows: use signed individual `channel.followed` events for the watched broadcaster. The hosted relay and the local app route require live verification and deployment before this is complete.

- [x] Streamerz account resumes at start: a saved sign-in is unlocked without a keyring prompt and
  refreshed once, like Twitch. "Resume sign-in" only shows when the keyring is locked or the API is down.
- [x] Sign-in pages: the browser tab after every login (Streamerz account, Twitch, Kick, YouTube,
  Spotify, Streamlabs, StreamElements, own apps) is one small, self-contained page in the Streamerz look,
  with the result, what to do next and no outside requests. Designed by the design agent.
- [x] Streamlabs and StreamElements check the Streamerz API before opening the browser: when the
  Streamerz app isn't available yet (waiting for the provider's review, or the helper is off), the card
  says so plainly, points to "your own app" or a token, and never sends the user through a login that
  can only fail. A late refusal names the provider, not Streamerz.

### Kick follows, one by one (owner decision, 2026-12-13: sources in Kick's Advanced settings)

Kick's public chat feed carries no follows (31 minutes on xQc: +491 followers, 0 events). Checked on
2026-12-13: Kick's own activity feed gets each follow as `FollowerAdded` (follower id, slug, name) on
`private-channel_<channel id>` of `wss://realtime.us-east-1.platform.kick.com/connection/websocket`
(Centrifugo). Its channel token comes from `POST web.kick.com/api/v1/realtime/auth/channel` only with the
kick.com website session (`session_token` as `Bearer`); the official OAuth token, cookies alone or no login
get an empty token. Kick's documented route is the signed `channel.followed` webhook, which needs a public
address: Streamer.bot does it through its own website.

- [ ] kick.com session (local, free, nothing on our servers): the user signs in to kick.com once in a
  browser window Streamerz opens with its own profile, Streamerz keeps the session sealed, opens the
  realtime connection and the private channel, renews both tokens before they expire (connection 2,700 s,
  channel 3,600 s), and runs Kick Follow per `FollowerAdded`, without repeats. When Kick stops giving a
  channel token the card says the kick.com session ended. Undocumented: Kick can change it without warning.
- [ ] Streamerz relay (official webhooks, on the owner's Cloudflare): only for accounts the owner turns on
  by hand (later the paid plans from US$0.50); only for the channel of the Kick login on that desktop; the
  desktop checks Kick's own signature, so the relay can't invent or change a follow; missed follows kept for
  24 hours.
- [x] Streamlabs forwards identified Kick follows from its existing socket. Link the same Kick channel
  in Streamlabs. A quick re-follow was missing from the live sample. Widget tests carry `isTest`.
- [x] Accounts > Kick > Follows offers Automatic, kick.com session, Streamerz relay, Streamlabs
  and Off. The old webhook switch migrates to Relay. A personal app uses the local signed callback.
  Automatic combines the available sources. It checks the watched channel against the Kick login
  before accepting Streamlabs events. Explicit Streamlabs also works without a Kick login if the user
  has linked that same channel. No follow is inferred from a change in totals.
- [x] Expose the choice through `kick_follows` and show limits in the picker, action details, forms,
  Help and MCP descriptions. Show a setup warning for a missing follow source. Keep unsupported
  Kick ad events out of the picker and explain them in imported actions.
- [ ] Verify each source with a real follow on the final desktop build and deploy the gated relay.
  The earlier live staging run predates the account and channel restrictions.

### Connectors between Streamerz and streamerz-web

- [ ] One versioned contract: `GET /api/v1/capabilities` (which helpers are on, which features the
  account has, the oldest supported desktop) read once per need, never polled; golden fixtures shared by
  both repositories' tests. The route and the helper check before a sign-in are done.
- [ ] "Open in Streamerz" from the website (templates, overlays, packs) through the paired device,
  never through a local port the page can reach.
- [ ] MCP and the core expose every account operation (status, back up, restore, packs).

### Website redesign (design agent)

- [x] New look and structure for streamerz.app: home, download, guides, Studio, Marketplace, account,
  sign-in result pages, in English and pt-BR, keeping its rules (static first, strict CSP, Lucide).
- [ ] Present live setup backups and AI overlays once they work.

### Live setup backup

Study: OBS reads its collection list only at start and rewrites its files on every switch and on exit,
and obs-websocket can't import a collection or quit OBS, so a restore writes with OBS closed (Streamerz
waits for it to exit, writes atomically, offers to start it and checks the result over the websocket).
OBS's own export carries no media and resets devices. Media doesn't compress and xz or zstd -19 cost over
200 MB of RAM, so text is deflated (already built in) and media stored as is: no new dependency.

- [x] Inventory (read-only, in Doctor and MCP): which OBS install (native, Flatpak, Snap, portable,
  Windows), its version, collections, profiles, every file a scene uses (known fields plus any setting
  holding an existing absolute path or `file://` URL, fonts by name, whole folders for local HTML),
  plugins the collections need (`plugin_manager/modules.json`, the OBS log) and the secrets to protect.
- [x] Local snapshots: files stored once by SHA-256 with an index that skips unchanged files, every
  snapshot complete on its own, one buffer of memory; Streamerz's settings and secrets taken from the
  running app. Same-computer restore with the existing verify, safety copy and rollback steps. Paths are
  stored as tokens at their JSON places already (built for the export); secrets are kept apart with the
  machine protection of `secrets.rs`. On the Backups page and in MCP (`obs_inventory`, `setup_backup`).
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
- [x] Choose what goes in a backup, locally and online. The chooser shows estimated sizes for OBS
  scene collections, OBS profiles, scene media, Streamerz settings, actions and commands, Community
  data, overlays and sounds. Restoring a selection leaves other Streamerz categories alone.
  MCP `setup_backup` accepts `kinds` and adds `sizes`, `online_list`, `upload`, `download` and
  `online_delete`. Unlock online backups in the app only.
- [ ] Optional: a snapshot when OBS disconnects.
- [x] Version 1.15.0 ships with local setup backups only. The website has no R2 binding.
  Online setup backups are off by default. Upload keeps a local copy. Download verifies the files
  and saves a local copy for preview before restore. Free accounts get 5 MB and one snapshot without
  scene media or sounds. US$0.50 a month gives 100 MB and five snapshots. US$1 a month gives 300 MB
  and ten snapshots. Grant plans by hand until checkout is available in streamerz-web.
- [x] Encrypt the manifest and file parts on the desktop. PBKDF2-HMAC-SHA256 derives a key from
  the passphrase and account salt. Each computer protects its saved key. AES-256-GCM seals parts of
  up to 8 MiB with a nonce derived from the content using HMAC. The desktop skips parts the account
  already has. The server sees categories, dates, sizes and sealed hashes. Names, paths, labels and
  file contents stay encrypted.

#### Online setup backup contract (v1, both repositories)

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

### AI overlays

Study (Meld Studio's Spark): one generated HTML/CSS/JS page per overlay, three.js shapes and canvas
particles, no generated media; its strength is the agent loop (write files, read console, run JS in the
page, fire simulated events, undo points), and its scene screenshot says nothing about masking the camera.
Streamerz does the same through MCP with any assistant, offline, and with privacy that tests prove.
Everything below runs only while a tool is called and reuses the Chromium `overlay_shot` already finds.

- [x] Study Meld Studio's AI overlay creation and list what Streamerz needs.
- [x] Pictures come back inline in MCP results, so assistants without file access see them.
- [x] `obs_layout`: canvas, scenes, items, positions, groups and filters, every source sorted by kind;
  unknown kinds count as private, capture and camera settings are never read, other browser sources keep
  only their host.
- [x] `obs_stage_shot`: the scene drawn from that layout alone, with a camera silhouette and test patterns
  for game, screen and window captures, and the real Streamerz overlays in place. Tests prove no
  screenshot request reaches OBS from MCP; the dev `obs_request` path can't send one either. The dev
  `ui shot` shows the window as the streamer sees it, live preview included.
- [ ] Animation: timed scenarios stored in the overlay and `overlay_frames` (one contact sheet of frames at
  set times with movement numbers), checks for broken text (`[object Object]`), long names (`set:edge`),
  and the page's CPU, frame rate and memory.
- [ ] Reproduce a screenshot: `overlay_reference` keeps the image and a plan of elements with a confidence
  each, `overlay_compare` scores each element, the assistant iterates until the score stops improving.
- [ ] Assets: pinned local copies of three.js and Lottie, downloaded fonts, frames from the user's video
  or GIF; undo for an assistant's edits (a small history per overlay).

- [ ] Run the full release checks and measure hidden memory and idle CPU with isolated settings.

## Version 1.14.0

- [x] Accounts and Integrations redesigned: one page per platform with its state, logins and settings;
  donations joined Integrations. Streamlabs and StreamElements sign in through the Streamerz apps (the
  secret stays in the Streamerz API) or through the user's own app, always configurable locally.
- [x] The Streamerz Streamlabs app is built in. StreamElements waits for its OAuth app.
- [x] Twitch can use the user's own Twitch app (Advanced, client ID only); changing it signs both accounts
  out. Kick's help says its own app is optional (the Streamerz app works without one).
- [x] Quick Configure: a guided first start and an AI route through the MCP server, with setup overview,
  doctor and quick tools in MCP.
- [x] Templates page: library and installed templates with version, icon, settings and hidden actions.
- [x] Pear Desktop through its API Server plugin: player sub-actions, triggers, a song request template,
  every step tested against a fake Pear Desktop.
- [x] Overlay editor shows a static scene with no test button; tables reorder columns; groups are
  collapsible everywhere and drawn alike in tables and the Actions tree.
- [x] TikTok chat smileys like [laughcry] show as TikTok's own pictures.
- [x] Chat and Stream redesign: centered empty states, live channels first, disconnected accounts in one
  section, and every unavailable action says why.
- [ ] Go live everywhere / End everywhere and the reusable YouTube Live setup ("Prepare next live"):
  designed in `docs/STREAM-PAGE.md`, moved to the next version. YouTube's game and vertical live stay a
  manual step in Studio (no public API; no browser extension for this).
- [ ] Spotify keeps "your own Spotify app": Spotify's development mode allows 5 users per app and needs
  the owner's Premium, so a built-in client ID can't serve everyone. A guided setup is next.
- [ ] Live tests: Pear Desktop (needs Allow in Pear Desktop), Streamlabs sign-in (needs the Streamerz API
  deployed with the app's secret and the app verified by Streamlabs).
- [x] Run the full release checks and measure hidden memory and idle CPU with isolated settings: 13.0 MB
  RSS hidden (v1.13.0: 12.5 MB), 0 CPU ticks in 30 s, with setup done (a new profile opens Quick Configure
  on each start until it is finished or skipped).

## Version 1.13.0

- [x] Create or schedule a YouTube broadcast from Stream, link an existing encoder key and explicitly
  go live when YouTube receives video. Explain the Studio delegation limit and link to Studio.
- [x] Clarify when the optional moderation extension is used and document the native moderation paths.
- [x] Use one size for ordinary chat emotes and enlarge only emotes marked by the Twitch power-up.
- [x] Fill the TikTok account dialog's width even on a wide desktop.
- [x] Align the fold button and moderation shield with the folded sidebar's page icons.
- [ ] Verify a private broadcast on a real YouTube test channel and verify native moderation on a live
  where the connected YouTube account is a chat moderator.
- [x] Run the full release checks and measure hidden memory and idle CPU with isolated settings.
- [ ] Measure hidden memory and idle CPU with Twitch and OBS connected (needs a test Twitch account, so
  the real logins are never renewed by a measured copy).

## Version 1.12.0

- [x] Chat can identify individual Twitch raiders from an explicitly connected browser moderator tab,
  matched by Twitch message ID.
- [x] Read YouTube's Live chat feed when the popout offers it. Handle approved replacements and keep
  held messages in the moderator view. Approve through the browser tab, or ban through the connected
  YouTube moderator account.
- [x] Pass the playback estimate and requester to Spotify Song Requested. Update installed song
  request steps in place and retain custom replies and commands.
- [x] Preserve local template settings during package updates and let template authors carry renamed
  settings forward from a specific installed version.
- [x] Give the Chat overlay a fixed bottom TikTok like area with bounded rows and columns, avatars, and
  an option to post the completed combo as a chat line.
- [x] Translate shared form labels, show logos in the reward platform picker, and check translation keys
  and catalog integrity in local verification and CI.
- [x] Icon-only buttons show their whole icon: Save, Hide and Quit in a narrow window, the Log folder and
  the section gear buttons had their icons cut down to a sliver by the label padding.
- [x] Stream page off air: Kick, YouTube and TikTok show the last live's title (YouTube's next scheduled
  one first), read with no login. TikTok keeps a title set off air for the next live and sets it through
  the extension when the live starts; a Kick change off air shows as the next live's.
- [x] TikTok reads a live up to three ways at once (its own connection, the extension's and, when turned
  on, a hidden Chromium's), each message once; a way that keeps missing what the others got is
  reconnected, the extension harder each time, and the extension reconnects to Streamerz within seconds.
- [x] Lighter: the open window takes 39% less memory (135 to 83 MB on an Intel GPU), the hidden program
  31% less of its own (PSS 9.1 to 6.3 MB). The window no longer loads OpenGL's driver beside Vulkan, big
  logos are drawn from a small size, the translations are built into the program instead of read at start,
  the relocations are packed and, hidden, library code is given back too and comes back a page at a time.
- [x] Faster pages: a page shows in the first frame after the click (read when the button goes down, the
  old page kept until the new one is ready), and under a flood of changes the open page is read a few times
  a second instead of about a hundred. Under 400 chat messages a second a page switch took up to 24 s, now
  about 0.2 s.
- [x] Lighter under load: a client that stays far behind on events is let go (one that never read kept
  every event: 422 MB after 12 minutes, now 132 MB), HTTP connections are capped, downloaded pictures are
  kept within a budget and animated ones played by one clock, and Twitch pins are asked about only while
  the chat shows. The chat keeps its scroll when a line is removed or changed.
- [x] `dev/torture.py`: a stress test that drives everything at once and watches for leaks.
- [x] Against Streamer.bot 1.0.7 (under Wine), the same server load for 10 minutes (20 subscribers, 2 that
  never read, clients coming and going, DoAction over WebSocket and HTTP): Streamer.bot grew from 415 MB to
  9 GB and kept it, used 5 cores and answered DoAction in 28 ms (WebSocket) and 62 ms (HTTP) at p95.
  Streamerz peaked at 62 MB (250 MB with its window open), used a third of a core (1.4 cores with the
  window, drawn in software) and answered in 1 and 2.6 ms; its memory after each quiet minute stayed level
  (0.06 MB an hour). With every client reading, Streamer.bot still reached 2.9 GB and 5 cores (16 and 21 ms
  at p95): the clients that never read cost it 6 GB, the rest is its own.
- [x] The window draws only what changed: a page read again the same (a timer moving a counter the page
  doesn't show) is not drawn again (25% of a core to 0.3% on a software renderer). A chat trimmed for its
  limits sends the lines that went instead of the whole chat again, the narrow navigation follows the
  window's width while folded, and pictures off screen are let go even when no new one comes.
- [x] Moderation mode: the shield beside the fold button (or Settings, Appearance) keeps only Chat,
  Moderation, Accounts, Community and Settings.
- [x] Moderation rules (Moderation page): words or phrases that delete the message, time out or ban, per
  platform, sparing VIPs or subscribers if asked. They start Off; Preview lists what they would do, Enforce
  does it, at most 20 at once and 2 a second per platform and once a minute per person.
- [x] The chat holds still under the mouse and shows how many new lines wait; they come in when it leaves.
- [x] Attach to late and replaced moderator feeds. Keep Twitch raid sources in private chat and show
  YouTube holds independently of the available approval controls. Report moderation results in the workspace.
- [x] Let actions opt into Chat, user card, message and event quick actions. Use the selected line or user
  for contextual arguments and give desktop and MCP the same operation.
- [x] Moderate TikTok from the chat: a host, or a moderator TikTok gave those rights (read from the
  account's own profile card on the live), mutes (5 s, 30 s, 1 min, 5 min or until the live ends), unmutes
  and blocks from a line's hover bar, its right-click menu and the user card, through the extension's
  signed requests. Phrase rules mute and block on TikTok too. A Twitch or Kick moderator lifts a ban from
  the user card, and a Twitch one warns with a reason (they accept it before chatting again). TikTok has no message delete or pin on the web.
- [x] TikTok usability: every TikTok message (command replies, Send Message, what is typed in Chat) goes
  out in one line, in order, 2 s apart unless Accounts > TikTok > Settings says otherwise (500 ms at the
  least), at most 10 waiting; what fails is said in the Chat tab instead of only the log. Song requests
  answer on TikTok (template 2.1.0 adds the reply to older copies, their commands keep their platforms),
  `!uptime` and `!title` answer there, and a command that answers on TikTok warns that TikTok may hide or
  limit its replies. Chatting and moderating need an account, not the owner's: the "only the channel
  owner can change it" warning stays on the owner's things (title, rewards), and TikTok's top gifters,
  stream info and seen viewers need only the chat. A row's tooltip no longer shows over the dialog a
  double-click opened. Checked against a public live: its chat ran a command 50 times in 80 s.
- [ ] Send a paced reply on umananaai's live with the extension and check TikTok shows it (needs a live).
- [x] Localize the bundled Chat overlay's like settings and summary default. Update liker rows by user
  and unsubscribe while the feature is off.
- [x] Bound pending external events by count and bytes, bound TikTok frame ingress, and skip creating
  duplicate payloads. Keep modified emotes within their cache budget and transform them off the UI thread.

- [ ] Verify Twitch and YouTube moderation in signed-in moderator tabs on live test channels.
- [ ] Run the full release checks and measure a hidden window with Twitch and OBS connected.

## Version 1.10.2: bug fixes

- [x] Preserve the UI process exit status and final diagnostic messages when its pipe closes.
- [x] Storage: a backup restore survives the restart; damaged settings and Community files are kept aside
  instead of overwritten.
- [x] Chat: drafts survive failed sends, autocomplete only fills the draft it was asked for, a failed read
  is retried, send buttons are off when nothing can send, Message all checkboxes redraw.
- [x] Queues and signals: Pending hides excluded running actions and refreshes when a run ends; drained
  signal queues are freed; typed dates are validated.
- [x] Speech: the speech queue no longer holds the settings lock while it unloads a voice (it could freeze
  the engine).
- [x] Connections: OBS and Streamlabs Desktop errors clear on edit, delete and disconnect; edits apply to
  running OBS connections; Kick and YouTube work after logging in without a channel; StreamElements and
  Streamlabs Retry works, their state shows, and a refused token stops retrying; clearing a channel
  without a login disconnects; DonorDrive skips unexpected replies instead of crashing.
- [x] Twitch: logging in while reading a channel switches to EventSub; the bot session closes on logout
  and stops on a refused token; a bot logged in or changed while connected gets its session at once; a
  failed channel lookup is shown and retried.
- [x] Dialogs: Enter does the main action and never closes a dialog unsaved; Channel Finder puts OK last;
  prompts focus their input; Overlay Export's Edit JSON works; the overlay page header folds to icons.
- [x] Pages: the Log search keeps its filter in view; Actions shows errors with nothing open; dropdowns
  update their labels; user cards show pictures that arrive late; lists stop relaying out every frame.
- [x] Lighter: a page switch or window move reads the page once and saves only real changes; chat and
  preview updates reach only their pages; chat lines no longer ask for the status.
- [x] Extension publishing stays retryable when a store fails or the version wasn't raised.
- [x] Safety: the Stream Deck server refuses other websites and needs the WebSocket password for
  settings, as the WebSocket server does.
- [x] Pickers and trees: Collapse all or a search keeps the pick and its form; Enter picks; Menu and
  Shift+F10 open a row's menu; a form that fails to load says why inside the picker; the description is
  said once; narrow windows give the tree room; the gift gallery fits and works with the keys.
- [x] Connections dialog follows the status while open; failed Retry, Undo and Redo say why; a rejected
  setting can be sent again with Enter.
- [x] Polls and stream: a prediction prompt resolves only the prediction it showed; Start All skips an
  output just set to Ignore; OBS hints apply only to their own OBS; a failed YouTube End Poll shows;
  a late refresh keeps newer pushed stream info.
- [x] Pages: images load again after a failed download; Community sorts dates by time; channel-only
  Twitch counts as a connection; rewards deleted on Twitch leave on Refresh.
- [x] Overlays: a page that reconnects gets the settings and controls it missed and loads saved files;
  Now playing clears a closed player; Read chat aloud goes on after Skip and hides its caption; the Alert
  box speaks when its sound fails; chat history and live lines don't repeat.
- [x] TikTok extension 1.4.2: Firefox recovers from a failed page load; a request is never cut off by the
  idle timer.
- [x] MCP: reading a page doesn't move the window's tab; rewards, group members and the log are reachable;
  slow requests get the time they need; plugins switch on only when they load; STREAMERZ_DEV=0 is off.
- [x] Windows and updates: a failed update or restart keeps a working program; the restart waits for the
  old one to finish saving; update files must match the platform; clipboard writes, the file watcher, an
  early tray Show and network-share paths work.
- [x] Releases: a rerun of an older release can't replace newer package repositories; pull request
  binaries are kept until the merge publishes them.
- [x] Voice: installing a voice doesn't leave the voice helper running.
- [x] MCP context: credentials are masked; connectors, accounts and readiness are read right (Spotify
  signed in or ready, a server that failed to start shows down); connect and disconnect refuse what isn't
  set up; reads with `peek` never look anything up; actions run from MCP say so; tool schemas and guides
  match what the tools take; the MCP smoke covers every tool.
- [x] Errors give advice that fits: OBS not set up, an overlay page closed, the HTTP server off, a missing
  action or trigger.
- [x] Voices over the WebSocket name their voice with `voiceId` (`id` is the request id); removing the
  default voice clears it.
- [x] Chat history limits are kept while history is off.
- [x] Overlays: event names follow Streamer.bot (old names still work); Publish says when a topic was not
  sent; donations reach the alert pages; a page's own saved values never reload it; the examples fix
  combos, platform /clear, goals, Countdown to's Add a minute and the control dock's confirm.
- [x] Overlay editor: Save works from any tab and Leave waits for it; reverting a field to its original
  drops it from the draft; drafts are validated before they're saved.
- [x] Chat layout, emotes and avatars: side-by-side pins, polls and AutoMod banners overlay the top of
  their own chat box; slow and emote-only notices sit above each composer; pin-countdown labels translate
  in both locales; Kick 7TV channel and personal emotes resolve cleanly; TikTok channel avatars load even
  when a handle starts with a dot.
- [x] Caches: legacy emote catalogs are pruned; failed image downloads back off without retry loops and
  cold disk hits refresh LRU order; emote refreshes cancel superseded fetches, parallelize providers,
  throttle personal 7TV lookups with 429 backoff and skip saving partial catalogs; avatar, TikTok room
  and present-viewer caches stay bounded.

Known and left: with several Streamer.bot Remote instances, a wildcard Wait for Signal can take a queued
signal out of arrival order.

The original Windows UI shutdown remains undiagnosed. Investigate if it recurs with an exit status or a panic report.

## Version 1.11.0: MCP, overlays and Streamerz account (planned)

Found by the 1.10.2 audits as missing features, not bugs. Kept out of 1.10.2 on 2026-12-04 ("None now, plan 1.11").

### Streamerz account, backups and My packs

Every Streamerz API feature is opt-in and has a local fallback; Streamerz works fully signed out. Use the API only where a
server secret or an ownership check is unavoidable.

- [x] Add one opt-in Streamerz account entry in Accounts. Open the existing Account Hub in the system browser for email sign-in and device approval. Reuse the browser launch, PKCE and loopback helpers in `src/oauth.rs` after validating the callback path, method, host and state on success and denial. Use the versioned desktop session API in Streamerz Web.
- [x] Store the cloud refresh credential separately in Windows DPAPI or Linux Secret Service. Allow a memory-only session if the credential store is unavailable. Keep the cloud account separate from Twitch, Kick, YouTube, TikTok and Spotify accounts. Show connected account, last backup and device revocation state without exposing credentials through core reads or MCP. Start no task or socket while the feature is disabled.
- [x] Add manual cloud snapshot and restore actions to Backups, using a typed portable export. Show the included data before upload and the restore summary before applying. Keep local rollback, machine-specific settings and provider credentials safe. Keep sign-in, backup and restore behavior in the core so the GPUI surface and MCP use the same operations.
- [x] Add My packs to Overlays. Retrieve a reviewed creator-granted pack through the authenticated API, verify its signed manifest and content hash, show requested permissions, and reuse the existing format-1 importer and OBS setup. Store only pack references and supported customizations in cloud snapshots. Already installed packs keep rendering offline.
- [ ] Kick through a Streamerz app (code done 2026-12-04; app registered and its client ID pinned 2026-12-05; needs the Worker secret and a real account test): complete the PKCE login and refresh through the Worker's stateless token helper (it adds the client secret and stores nothing), keep tokens in the OS credential store and call Kick directly. Keep the user-configured app as the no-server path. Test consent, a chat send, refresh and disconnect with a real account.
- [ ] Test a fresh Linux install against the staging Account Hub, GoTrue and Worker: sign in, back up, restore on another install, import a granted pack and render it in OBS, then revoke one install. Windows runs the Wine smoke until real Windows hardware is available (not a release blocker).
- [ ] Sign each release's checksums with the Streamerz Ed25519 release key in CI and pin the release key and an offline backup key in the app (keys pinned and CI secret set 2026-12-05; tick after the first signed release updates cleanly). The updater refuses an update whose signature or checksum does not match. Authenticode through SignPath waits for its approval and is not a release blocker.
- [x] Back up to a folder: the same typed snapshot written to and restored from a folder the user picks (a synced folder works as a no-server cloud). Cloud snapshots stay optional.
- [x] Free and official packs from signed static files on the site, verified with the same pinned pack keys, with no account and no API call.
- [x] Study an extension-free TikTok mode (2026-12-04): technically possible on Chromium through the DevTools pipe and a
  dedicated profile (TikTok signs requests in a headless tab, cookies persist after a visible login), but risky: the
  automation flag must be turned off or search breaks, an active headless browser costs about 430 to 490 MB against about
  107 MB for the extension's offscreen document, and Firefox has no CDP. Keep the extension as the main path.
- [ ] Optional, after the owner provides a consenting test TikTok account: validate signed-in chat sends and LIVE
  center pages over CDP for 30 minutes. Only if that passes, add an opt-in Chromium "direct" backend behind the same
  bridge API (about 7 to 9 days), with the extension kept as the fallback.

Linux status (2026-12-04): the first four items pass a native run against local GoTrue, Mailpit and the Worker, including a real OBS Browser Source (see [testing](docs/TESTING.md#version-1110-streamerz-account-local-verification-2026-12-04)). Packaged Windows, staging and release signing remain open.

The service contract, provider rollout gates and test matrix are in the [Streamerz Web 1.11.0 integration plan](https://github.com/PedroZamecki/streamerz-web/blob/main/PLAN.md#streamerz-1110-desktop-integration).

### Desktop look and weight (Linux first)

- [x] Follow the desktop's look live (2026-12-05): dark or light, accent, high contrast and reduced motion from the
  xdg-desktop-portal (GNOME's own settings as a fallback), and the whole palette from Omarchy's current theme and
  KDE's `kdeglobals`, read again when they change. Desktop colours (Settings, on by default) turns it off. Every
  text colour is checked against WCAG AA (7:1 in high contrast) and fixed if a palette is too faint. The tray
  follows the same look. KDE is tested with its file format only, not on a real Plasma desktop yet.
- [x] An idle window sleeps (2026-12-05): X11 parks its refresh timer when nothing changes (it drew 60 frames a
  second, 0.9% CPU), idle blocking-pool threads end, and the renderer's D-Bus runtime uses one thread. Idle
  renderer: 0 wakeups a second on X11 and Wayland (was 62.9 and 4.1), 47 threads on Wayland (was 60).
- [x] Fat LTO with one codegen unit for releases (2026-12-05): binary 51.7 to 37.4 MB, open-window backend 32.3 to
  28.3 MB RSS, Wayland renderer 276 to 252 MB; a release build after a change takes about 2 minutes longer
  (273 s against 153 s on 12 cores). CI keeps main's dependency caches warm so only Streamerz itself is rebuilt.

### Existing MCP and overlay scope

MCP:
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

Overlay pages:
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

Overlay editor:
- [ ] Duplicate an overlay (name prompt, copies files and settings).
- [ ] Edit an overlay's text files in the Code tab (Open Folder stays).
- [ ] Author setting declarations and saved test sequences in the window, as `overlay_save` can.
- [ ] Media: video thumbnails, drop to add, font samples, a grid view and a playback device.

TikTok extension:
- [x] Resolve the newest published `tiktok-extension-v*` signed Firefox `.xpi` release dynamically (instead of failing with 404 when `EXTENSION_VERSION` is ahead of AMO signing).

## Moderation workspace

See `docs/MODERATION-FEASIBILITY.md` for platform capabilities and verification gaps. Show the source and completeness of each list; never present observed history as a complete platform list. Keep platform operations in the core and expose them through MCP. The shared Show selector displays one moderation section at a time, keeping review queues, protection settings and linked accounts reachable without scrolling through every list.

- [x] Add Twitch bans and timeouts, AutoMod review, unban requests, suspicious users and supported protection settings, using the documented APIs and EventSub.
- [ ] Add Kick moderation actions and available activity, and investigate authenticated access to its dashboard lists and settings.
- [x] Add YouTube moderation actions and locally known bans, preserving ban IDs and marking incomplete history.
- [ ] Verify TikTok's authenticated LIVE moderation lists and actions, and integrate the verified capabilities through the browser bridge. Mute, unmute and block are integrated (endpoints read from TikTok's web bundle: `/webcast/room/silence/`, `/webcast/room/unsilence/`, `/webcast/room/kick/user/`, rights from `/webcast/user/` `user_attr`); left: a live test on a moderated live, and the lists.
- [x] Add explicitly linked platform identities and selected cross-platform actions with individual results.
- [ ] Build the moderation workspace with shared controls, verify narrow and wide screenshots, test MCP and real services where available, and record results.

Streamerz is a light stream automation app in Rust, built like songrequestz and tikstream: one small exe, GPUI window + tray,
~nothing idle. Same model as Streamer.bot (actions made of sub-actions, fired by triggers, with
variables, commands, timers and queues), same data format (imports Streamer.bot exports, reads its
`actions.json`), and the same WebSocket/HTTP/UDP servers, so songrequestz, tikstream and existing overlays
connect to it without changes.

Platforms: **Twitch, OBS Studio, Kick, YouTube, Streamlabs Desktop**, then the chosen integrations.
Every documented trigger and sub-action for those is in scope. `COVERAGE.md` lists each one, and each
phase ticks its own items there.

Development starts only after this plan is agreed. Work in versions, with one branch and one PR per
version. Implement its phases on that branch, following `AGENTS.md`.

## Decisions (agreed)

| topic | decision |
|---|---|
| Name / repo | `Streamerz`, repo `streamerz`, public GitHub `PedroZamecki/streamerz`, MIT. Same rules and CI as songrequestz (`CLAUDE.md`). |
| Compatibility | Drop-in for Streamer.bot's servers: WebSocket (127.0.0.1:8080, `/`), HTTP (7474), UDP (4242). The WebSocket server is on by default (127.0.0.1:8080, no auth); HTTP and UDP are off by default. GetInfo/Hello report version 1.0.7 (the Streamer.bot API level copied), the instance name (default "streamerz"), and an extra `streamerz` field with its own version. Same requests, events, auth and JSON. songrequestz stays a separate app with no changes; it connects to Streamerz exactly as it does to Streamer.bot. |
| Data model | Streamer.bot's own model and field names (`actions.json` v24: actions, `subActions` with numeric `type`, triggers, queues, groups, commands, timers, globals). Import Streamer.bot export strings from day one. Export works too, so actions can go back to Streamer.bot. |
| Type codes | Built from Streamer.bot.exe's .NET metadata (sub-action/trigger enums and their property names), read with a decompiler, for interoperability only. Only the code↔name/field mapping goes into the repo; no Streamer.bot code or data. |
| Unsupported on import | Kept untouched (so a re-export loses nothing), shown disabled, logged once, skipped at run. This applies to C# code, out-of-scope integrations and the later extras. |
| Scripting | No C#. The "Run a Program" sub-action is extended: it runs any exe/script, passes the arguments as JSON on stdin, and reads `key=value` lines or a JSON object from stdout back into arguments. No embedded interpreter. |
| Variables | Full Streamer.bot parity: `%arg%`, `~global~`, persisted and temporary globals, user globals, inline functions (`$math()$` style, same names and syntax as the docs), same argument names per trigger. `$math()$` covers a common subset of mXparser: numbers, `+ - * / ^ %`, parentheses, comparisons, `& | ~`, abs round floor ceil min max sqrt exp ln log log10 sin cos tan asin acos atan sign rand/rnd, pi and e; anything else gives NaN with a log line, as Streamer.bot does. `%x:format%` follows .NET format strings in the OS locale (glibc locale data on Linux, Windows' own on Windows). |
| Editor | Native GPUI window + tray (starts hidden), with the same tabs and panes as Streamer.bot: Actions (groups tree, sub-actions list, triggers list), Commands, Platforms, Stream Apps, Integrations, Servers/Clients, Settings, Log. The zinc look, dark and light. Tools: action history (last N runs with their args, re-run), pending queue view (running/queued per queue, clear), test trigger (fire any trigger with sample args). |
| Storage | One `streamerz.json` next to the exe: settings, actions, commands, timers, queues, globals, user data and tokens. Gitignored. Written atomically (temp file + rename) with a `.bak` of the previous version. A save after a failed load keeps the damaged settings in a separate `.damaged` copy. |
| Twitch | EventSub WebSocket for chat and every event, Helix REST for sub-actions, no IRC. Broadcaster account plus an optional bot account (chat is sent as the bot when set, as in Streamer.bot). Device-code OAuth with our public client ID, so there's no secret in the exe. |
| Kick | Read through Kick's public Pusher websocket (what kick.com uses): chat, subs, gifts and more, with no login. Individual follows need a source in Accounts > Kick. The official API with OAuth is used to send chat and moderate. Kick requires a secret even for refresh, so the Streamerz Kick app logs in through the Worker's stateless token helper (it adds the secret and stores nothing). The **user's own Kick app** (client ID + secret pasted in Settings) stays the no-server path and wins when set. Official webhooks are optional, through a user-run tunnel to the local HTTP server, with signatures verified (RSA-SHA256, Kick's public key). |
| YouTube | Read chat and events through InnerTube (what the youtube.com page uses): no quota, no login. The official Data API with Google OAuth, through **the user's own Google client** (Desktop app, pasted in Accounts > YouTube > Advanced, like Kick: nothing shared is shipped) is used to send messages, moderate and set the title/description. If InnerTube breaks, the fallback is the official gRPC `liveChatMessages.streamList`, which Streamer.bot itself uses. |
| OAuth apps | Twitch has a shared app: a public client ID with no secret (device code). Kick has a shared app whose secret lives only in the Worker, with the user's own app as the fallback. YouTube uses the user's own app. No secret is ever in the repo or the exe. |
| Security | Tokens and cookies live in the OS keychain (Windows DPAPI, Linux Secret Service; `streamerz.json` with 0600 when there is none), are revoked on logout and never logged. The WebSocket and HTTP servers refuse browser origins other than local ones (`null`, `file://`, localhost) and an allowlist in Servers; clients without an Origin (apps) are unchanged. Importing actions that run programs asks first. Minimum scopes per account. |
| Stream apps | OBS Studio (obs-websocket v5) and Streamlabs Desktop (its websocket API). Meld Studio and PolyPop are not supported. |
| Integrations | Opt-in and off by default; a disabled one opens nothing. In scope: donations/shops (Ko-fi, StreamElements, Streamlabs, Patreon, Fourthwall, Throne, Tipeee, Treatstream, DonorDrive, Pally, Shopify, Streamloots) and webhooks/remote (Discord, IFTTT, pronouns, Streamer.bot remote instances). |
| OS | Windows + Linux (Wayland, ksni tray). CI releases a Windows exe and, on Linux, the AppImage, the program alone, .deb, .rpm, Arch and Flatpak packages, with signed APT, DNF/zypper, pacman and Flatpak repositories on GitHub Pages so the system updates them. |
| Budget | Hidden window, Twitch + OBS connected: < 25 MB RSS and ~0% idle CPU, measured and written in every PR. Streamer.bot uses ~300 MB. |
| Dependencies | The songrequestz set (tokio single-thread runtime, tokio-tungstenite, futures-util, serde, serde_json, sha2, base64, ksni/zbus, tray-icon/windows-sys, embed-resource), plus **native-tls** (SChannel/OpenSSL, through tokio-tungstenite's feature), **flate2** with miniz_oxide (import/export), serde_json's **preserve_order** (indexmap, so Streamer.bot's JSON keeps its key order), and **rsa** (Kick webhooks only). No webview (wry/tao were removed in 1.1.0: TikTok uses the user's own browser). Pictures are decoded by the window, not the core. The window is the `frontend/` crate (GPUI and gpui-kit), kept out of the core's dependencies. HTTP is a small HTTP/1.1 client written here over tokio + TLS, with keep-alive per host. **tokio-native-tls** (the crate tokio-tungstenite's native-tls feature uses, for HTTPS), **regex-lite** (If/Else, While, Switch and regex commands; .NET's backreferences and lookaround aren't supported). Anything else needs a question first. |
| TikTok | Public LIVE reading is native through `webcast.rs`. The optional extension is the single account for signed search, authenticated reading and sending (`tiktok_bridge.rs`). It uses TikTok's own scripts in an offscreen browser frame, with no visible helper tab, and recovers discarded contexts on demand. Chromium background mode permits use with all browser windows closed. Separate broadcaster and bot logins are retired; reader cookies are requested from the browser only when connecting and remain in memory. Each Streamerz pins one extension version (`EXTENSION_VERSION`: the copy it writes to disk and the signed Firefox add-on it downloads) and accepts a range of message protocols, so store copies that update themselves keep working; outside the range the setup says which side to update. Firefox gets an MV2 build with a persistent background page; AMO signs it unlisted, and `publish-extensions.yml` (manual `workflow_dispatch`, with independent per-store tracking) attaches each signed version to a prerelease tagged `tiktok-extension-vX.Y.Z`, where Streamerz downloads it. |
| Chat commands | Commands keep Streamer.bot's `sources` bitmask (Twitch 1/2/8, YouTube 1024, Kick 2097152, TikTok 4194304), so each command chooses its platforms. Built-in commands (`!commands`, `!command add/edit/remove`, `!command platforms`, `!so`, `!uptime`, `!title`) are normal commands created on first run, editable and disable-able. Replies go to the platform the command came from; a command can opt in to reply on all connected platforms. |
| Not in scope | Meld, PolyPop, Elgato, VTube Studio/Voicemod/Speaker.bot/TITS/Crowd Control/HypeRate/Pulsoid/Lumia/Streamfog/mtion, the Streamer.bot website integration/cloud, C# and plugins. |
| Later (own phases, after phase 14) | Quotes, credits, points, users/first words; sounds and TTS; file I/O, file tail, folder watcher, process triggers; hotkeys/inputs and MIDI; Decks, HTML overlay, multi-platform chat window. |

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

- [x] The window: every page, its dialogs, menus, forms and prompts, from core models.
- [x] Automation schemas, picker metadata, emote catalogs, validated edits, server schemas and settings in the core.
- [ ] Make every core operation accessible through MCP and test access without a window.
- [ ] Finish shared keyboard behavior in dialogs, selectors and JSON editing.
- [ ] Check every page on Windows (native, or under Wine with `dev/windows.sh smoke`).

## Architecture

- `main.rs`: config, shared `Status`, and the single-thread tokio runtime. The window is the `frontend/` crate
  (GPUI), a child process of the same executable (`--frontend`) that the core (`src/core/`) serves over pipes.
- `model.rs`: Streamer.bot data types (serde, unknown fields kept as raw JSON so nothing is lost) and
  `types.rs`, the code↔name table.
- `engine.rs`: trigger dispatch, action runner, queues (blocking/concurrent, pause), random/weights,
  always-run, nested actions, signals, delays (timers on tokio, never polled), variable/inline function
  expansion, history and pending.
- `servers/`: WebSocket, HTTP and UDP servers, plus WebSocket clients and custom servers (from triggers).
- `http.rs`: the small HTTPS client. `oauth.rs`: device code, PKCE with a loopback listener, refresh.
- One file or folder per platform/app/integration (`twitch/`, `obs.rs`, `kick/`, `youtube/`,
  `slobs.rs`, `integrations/<name>.rs`). Each is a task started only when enabled and stopped on disable
  (`watch` config like songrequestz).
- `frontend/`: the window's pages and the shared controls (`frontend/src/controls/`), drawn from core models.

Event flow: a platform task parses an event, turns it into a trigger and its arguments, and passes it to
the engine; the engine runs the matching actions and emits WebSocket events. Sub-actions call back into
platform handles through channels, never through shared locks held across awaits.

## Protocols (references, verify each when its phase starts)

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
- obs-websocket v5 `ws://127.0.0.1:4455`: `Hello` → `Identify` (sha256 auth like above, with event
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

## Setup (repo owner, once, before the phases that need it)

- Twitch (phase 6): dev.twitch.tv → Register application. Client type **Public**, redirect
  `http://localhost`, category "Application Integration". Enable Device Code Grant. Put the client ID in
  the code (it's public).
- Google: nothing for the owner (each user makes a Desktop OAuth client; README has the steps).
- Kick: nothing for the owner. Each user creates their own app at kick.com → Settings → Developer, and
  README documents the steps.

## Definition of done (every phase)

- It works against the real service, live where possible, and side by side with the real Streamer.bot
  for behaviour and JSON shapes.
- The phase's `COVERAGE.md` items are ticked, or struck through with the reason.
- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` and the Windows check
  pass.
- One test for each piece of non-trivial parsing or logic (Streamer.bot JSON, event parsing, variable
  expansion), with no frameworks.
- Hidden RSS and idle CPU are measured, written in the PR description, and within budget.
- README (user-facing) and DEVELOPING.md (dev notes) are updated, and the phase is ticked here.

## Phases

- [x] 0. Plan, rules (`CLAUDE.md`/`AGENTS.md`), commit hooks, the `commits` CI check, coverage list.
  Public repo with the songrequestz settings (merge commits only, never squash; delete branch on merge, "protect main" ruleset).
- [x] 1. Scaffold:
  - Cargo, single-thread runtime, `streamerz.json` (atomic save + `.bak`), shared status, log.
  - Window and tray skeleton from songrequestz (starts hidden, autostart, dark theme), with the icon.
  - CI: `lint` (rust + commits); `build` with the Windows exe and Linux AppImage on PRs and releases.
  - Add `rust`, `windows` and `linux` to the ruleset's required checks.
  - Measure empty baseline RSS: 10.1 MB hidden, 0 CPU ticks in 30 s idle (Linux, release build).
- [x] 2. Data model and import/export:
  - The type table from Streamer.bot.exe's metadata (a local extraction step, documented in
    DEVELOPING.md; throwaway scripts outside the repo, Python dnfile since there's no .NET SDK).
  - Model types that keep unknown fields.
  - Read Streamer.bot's `actions.json` and import/export strings, both round-trip byte-for-byte on the
    JSON.
  - Tests: hand-made fixtures of each export version (v3, v10, v23) and of actions.json, committed; the
    docs' sample exports (all 10) and the real Streamer.bot's actions.json through `STREAMERZ_SAMPLES`,
    not committed (the docs have no license; actions.json is user data).
- [x] 3a. Engine core:
  - Sub-action field table (code → name, category, JSON fields) from the metadata, next to the type codes.
  - Triggers, actions, queues, history, pending and test trigger (no UI yet).
  - Variables, formatting (OS locale) and inline functions.
  - Sub-actions: action queues, actions, arguments, delay, globals, logic, misc, signals, triggers; C# kept
    and skipped. Triggers: Custom, Test, Streamer.bot Started, global variables.
- [x] 3b. Engine, the rest:
  - Commands (permissions, cooldowns, aliases, regex) and their sub-actions and triggers.
  - Timers (cron deferred: see open points), Fetch URL, UDP Broadcast, user groups, and the extended
    Run a Program.
  - Tick the rest of COVERAGE "Phase 3".
- [x] 4a. Servers:
  - WebSocket (requests, auth, events), HTTP and UDP drop-ins. Events are emitted as the engine fires
    them; the platforms' own events come with their phases.
  - Answers match the real Streamer.bot's byte-for-byte where it can be compared (captured from it).
  - On 8090, songrequestz and real Streamer.bot clients must work unchanged.
- [x] 4b. WebSocket clients and custom servers, with their triggers. Tick the rest of COVERAGE "Phase 4".
- [x] 5a. Editor, actions: the Actions tab (groups tree, drag-reorder, sub-action list with enable/disable
  and nesting for logic, triggers list), import/export dialogs, test trigger. Sub-actions and triggers
  without their own form open as editable JSON (validated on save).
- [x] 5b. Editor, forms: a form for every core sub-action and trigger.
- [x] 5c. Editor, the rest: Commands, timers, queues, globals viewer, server settings, history and
  pending views.
- [x] 6. Twitch A:
  - Login (broadcaster + bot) and the EventSub session.
  - Chat in and out: messages, whispers, announcements.
  - Follows, subs, gifts, cheers, raids, first words, stream online/offline.
  - Their sub-actions and forms.
- [x] 7. Twitch B:
  - Channel points rewards (create/update/redemptions), power-ups.
  - Polls, predictions, goals, hype train, community goals.
  - Channel info (title, category, tags), clips, markers, ads.
- [x] 8. Twitch C:
  - Moderation (bans, timeouts, unban requests, AutoMod, shield mode, warnings, chat settings).
  - Shared chat, Guest Star, user groups.
  - Third-party emotes and the rest of the Twitch list. COVERAGE Twitch complete.
- [x] 9. OBS Studio: connection settings, every sub-action (including raw/batch) and trigger.
- [x] 10. Kick:
  - Pusher read, and user-app OAuth for send/moderation.
  - Optional webhooks with signature check.
  - Every trigger and sub-action.
- [x] 11. YouTube:
  - InnerTube chat and events (messages, Super Chats/Stickers, memberships, gifts, polls…).
  - Google OAuth to send/moderate and set the title/description; viewer counts.
  - Every trigger and sub-action.
- [x] 12. Streamlabs Desktop: every sub-action and trigger.
- [x] 13. Donations and shops: one integration per commit, each opt-in. Check each one's transport first
  (socket, REST or webhook through the same tunnel as Kick) and ask if one needs Streamer.bot's cloud.
- [x] 14. Webhooks and remote: Discord webhook, IFTTT, pronouns (alejo.io), Streamer.bot remote instances
  (signals/triggers between instances, also with a real Streamer.bot).
- [ ] 15. Hotkeys, inputs and MIDI: keyboard simulation, mouse click trigger and MIDI In/Out. Speech recognition and voice control were retired for 1.6.0.
- [ ] 16. Streamer.bot Decks, Stream Deck, HTML overlay and chat window: Stream Deck sub-actions and triggers, Decks item/page controls, and multi-platform chat window action triggers.
- [ ] 17. File I/O, file tail, watcher and process triggers: File sub-actions (write, read lines, read specific/random line, file/folder exists, set file tail state), file watcher triggers, file tail trigger, process started/stopped triggers.
- [x] 18. Command sources and test hooks: fix Kick's (2097152) and TikTok's (4194304) command source bits
  and the TikTok checkbox, and run TikTok Send Message (43001, never routed). `InjectChat` and `GetChatOut`
  WebSocket requests (only with `STREAMERZ_DEV=1`) test every platform's commands without live channels.
- [x] 19. Accounts tab: one row per platform (status, channel, Connect, Broadcaster/Bot Login), details
  under "Advanced". Google loopback OAuth for YouTube, Kick PKCE with the user's app, tikstream-login for
  TikTok, tokens refreshed before use. Replaces the four platform tabs. Kick's rotated Pusher key fixed.
  YouTube logs in with the user's own Google client.
- [x] 20. Security (see Decisions): keychain storage, revoke on logout, origin check and allowlist, token
  redaction, import warning for Run a Program, minimum scopes. Linux keeps one random key in the Secret
  Service and encrypts with HMAC-SHA256 (counter mode, encrypt-then-MAC; sha2 only, no new crate).
- [x] 21. Chat tab: every platform's chat together, side by side or alone; one send box (a platform or
  All connected, as bot or broadcaster) with emoji/emotes converted per platform. WebSocket SendMessage
  sends to any platform. Fixed on the way: YouTube read (InnerTube needs the chat page's continuation and
  the channel's live video), YouTube send (live chat id, not video id), YouTube auto-connect, Kick channel
  change keeping the old chatroom, one shared TLS setup instead of one per request.
- [x] 22. Built-in commands (`!commands`, `!command add/edit/remove/platforms/show`, `!so`, `!uptime`, `!title`)
  as ordinary editable commands with Streamerz-only `builtin`/`response`/`replyAll` fields; text replies
  for any command; new commands work on every platform.
- [x] 23. TikTok native read (`webcast.rs`, ported from piratetok-live-rs): chat, gifts, likes, follows,
  shares, subscriptions and joins without tikstream or TikFinity; the bridge URL and Start tikstream removed.
- [x] 23b. TikTok window (`tiktok_web.rs`, wry/tao): TikTok's login page, and sending by typing into the
  live page's chat in a hidden window (video paused) that opens on first send and closes after 2 idle
  minutes. Its own `Streamerz-tiktok` binary on Linux, `Streamerz.exe --tiktok` on Windows; tikstream-login
  no longer needed.
- [x] 24. Images and icons: the window decodes PNG, JPEG, GIF, WebP and SVG; web pictures fetched on the engine's
  thread into `cache/` next to `streamerz.json`, decoded only while the window shows them and freed when it hides.
  Platform and app logos (Simple Icons, CC0) on the section titles; profile pictures in Accounts (Twitch, Kick
  and YouTube from their APIs, TikTok seen at login, or its live lookup). The status bar shows "2/4 connected"
  (each platform, and OBS/Streamlabs when set up, in its tooltip; a click opens Accounts).
- [x] 25. Emotes in chat: a chat view that draws text, emote pictures, platform logos, role badges and name
  colours. Twitch, Kick and YouTube emotes, the channel's BTTV, FFZ and 7TV ones (7TV on Kick too), Unicode
  emoji as Twemoji pictures; animated WebP moves only while it's on screen (one 50 ms timeout, re-armed by
  drawing). The picker shows pictures: the account's own emotes, third-party ones, every emoji by group. BTTV, FFZ
  and 7TV are asked for WebP; TikTok's
  subscriber emotes stay text until a live with them can be checked. Native YouTube emotes are shown in
  received chat but omitted from the picker because the sending API accepts text only.
- [x] 26. Ready-made actions: Actions > Templates (nothing created by itself), in `templates.rs`: welcome first
  chatters, thank follows, subscriptions, gifted subs, cheers/Super Chats, TikTok gifts, raid welcome and
  shoutout, OBS scene on raid, socials and hydrate timers, `!lurk` and `!discord`. Ordinary actions (one per
  platform where they send differently), commands and timers in a "Templates" group.
- [x] 27a. Twitch triggers: about 45 triggers that never fired now do (Hype Train Level Up, Pyramids, AutoMod,
  blocked/permitted terms, unban requests, warnings, suspicious users, automatic rewards, power-ups, Prime/gift
  upgrades, Pay It Forward, Bits badge tier, shared chat notices/bans/deletes, Viewer Count, Present Viewers,
  Upcoming Ad, Sub Counter Rollover, BTTV/7TV emote changes), with every documented variable. Subs, resubs,
  gift bombs, raids and cheers fired twice (chat notifications and their own subscriptions): now once. Chat
  mode triggers fire only on a change. Polled ones (viewers, present viewers, next ad) poll only while live
  and an action uses them; BTTV/7TV sockets open only for their triggers. New scopes: blocked terms, moderators,
  VIPs (log in again). Not deliverable without IRC/PubSub: Watch Streak, Modiversary, community goals.
- [x] 27b. YouTube, Kick, OBS: YouTube's Broadcast Started/Ended, Statistics Updated, Present Viewers, New
  Subscriber, Sponsor Only, Poll Updated and BTTV/7TV emote triggers fire, and every item has the documented
  YouTubeUser/Broadcaster/Broadcast variables (publishedAt, profile picture, input#, emotes/parts, Super Chat
  amount in micros and currency, member months and level, poll options). Kick follows the payloads recorded
  from kick.com's Pusher (bans came with an object user, so names were blank), with KickChat/KickUser
  variables, recipients, Kicks, stream and category changes; Viewer Count and Present Viewers poll only when
  used. OBS: obs.* variables, old scene, and Streaming/Recording Stopped no longer fire when an output starts.
- [x] 27c. StreamElements and Streamlabs alerts over their socket.io APIs (only a webhook nothing sends was
  there); DonorDrive polling.
- [x] 28. MCP: `streamerz --mcp`, a Model Context Protocol server (stdio, no new dependency) driving a running
  instance through its WebSocket: status, log, actions, run an action, list/fire triggers, inject chat and
  read what would have been sent. New dev-only requests (`STREAMERZ_DEV=1`): FireTrigger, GetLog, GetStatus.
  The repo's `.mcp.json` points at a dev instance on 8090. Phase 27b moves after it.
- [x] 29. Chat: animated Twitch emotes (GIF, `gif` crate); click a name for a card with everything known about
  that user on its platform; sending goes to the platform shown; only platforms that are set up show in the
  views, the side-by-side panes and the send list.
- [x] 30. Accounts and pictures: TikTok's profile picture, sharper pictures everywhere, another channel than the
  broadcaster's only under Advanced, and the window coming back as it was left (tab, chat view, size).
- [x] 31. Connections: the status bar counts every connection that's set up (platforms, OBS, Streamlabs
  Desktop, donations...); clicking it shows each one's state (connecting, connected, failed and why) with a
  retry button and a link to its settings.
- [x] 32. Hotkeys: Hotkey Press triggers through the desktop's Global Shortcuts portal on Linux (no sudo, no
  input group: the desktop asks the user) and RegisterHotKey on Windows; "press the keys" to set a
  trigger's shortcut. Changed in 1.4.0: X11 uses the X server for keys and clicks (no setup); Hyprland
  gets its binds from Streamerz through its socket; Wayland clicks (and keys where there's no portal) read
  the devices once the user allows it in the trigger (a udev `uaccess` rule for mice only, or keyboards
  only, added through polkit and removed by the same button). Mouse Click gets a Button filter, set by
  clicking with it.
- [x] Chat emotes follow the channel read (not the logged-in account's) and each chatter's personal 7TV set,
  asked once per chatter (400 kept); 7TV sets come from its GraphQL API (60 KB, not 2.4 MB). BTTV personal
  emotes and FFZ user sets are not covered (no public API for BTTV's).
- [x] 33. Cache: the BTTV/FFZ/7TV emote lists and the accounts' picture URLs kept in `cache/` (used at once,
  fetched again in the background after a day), user card lookups reused for 10 minutes, and the pictures
  kept under 50 MB (least recently shown go first). Faster start was dropped: it's fast enough.
- [x] 34. Fixes: TikTok says when an account has never gone live (TikTok's live service answers "not
  found" for those) and logs a reason once, not every 30 s; chat shows only the platforms connected or with
  chat in the log, and follows connections as they come and go; the emote picker fills its grid after it's
  shown (it was one emote a row on first open).
- [x] 35. Real badges: Twitch's own badge pictures (sharp) instead of drawn role badges, the ones the
  chatter wears, with spacing; chat settings: timestamps on/off, badges on/off. Active emote-only and slow modes
  appear above the composer, with the platform named in combined chat.
- [x] 36. Message actions on hover (Twitch-like): reply, copy, pin (Twitch), delete (Twitch, Kick), timeout and
  ban (Twitch, Kick, YouTube); lines deleted or banned anywhere leave the chat.
- [x] 37. Emote picker like 7TV's: per-platform and per-account provider tabs (Favorites, platform native
  via Twitch Helix `chat/emotes/user` & Kick `/emotes/{slug}`, 7TV, BTTV, FFZ, Emoji), search across tabs,
  collapsible section headers, empty-state notes, and right-click favorites. Tabs are icons (the open one
  named, favorites a star), one fixed line on top holds the emotes the user sends most, the grid keeps a
  scrollbar and animated emotes play. It offers only what the sending account can use: emotes only seen in
  someone else's message (another channel's subscriber emotes) are left out of the picker and stay text in
  the send box, and the bot is not offered the channel's Kick subscriber emotes. While the chat keeps lines,
  every picture of the catalogs is put on disk in the background (half the picture cache at most).
- [x] 38. Recent chat on connect: persisted `cache/chat-history.json` plus pre-join platform history
  (Twitch recent-messages, Kick v2 messages, YouTube initial/pre-join live chat, TikTok history comments)
  merged before `"Welcome to the chat room!"`; platform-authentic badges and colours everywhere.
- [x] 39. Per-pane chat boxes & connection self-healing: individual `[Avatar] [Input] [Emotes] [Send]` bar
  under each chat pane with an account selector popup, discrete `"Message all"` popup in the top bar,
  D-Bus keyring retry + background/interactive unlock, Twitch EventSub supervisor, and OBS/Streamlabs-woken
  standby mode for offline YouTube & TikTok channels.
- [x] 40. Quotes, credits, users and first words: a Community tab (users seen in chat, quotes with
  add/edit/delete, the stream's credits); quote sub-actions and Quote Added; GetCredits/TestCredits/
  ClearCredits filled; one First Words cache for every platform (Reset First Words, ClearFirstWordsCache).
- [x] 41. TikTok triggers and sub-actions beyond chat, gifts, likes and follows: Viewer Count Update (with
  the top viewers), Stream Online/Offline; Get Top Gifters and Get Stream Info from per-live tallies (combo
  gifts counted once, when they end); TikTok in GetEvents.
- [x] 42. Visual polish across every tab: flat rounded look in zinc colours (like shadcn/ui) for every
  button, field, list and tab, drawn by two box functions; the open tab joins its page; light theme too.
- [x] 43. More visual work: column titles over the lists, a hint in empty lists and trees, placeholders in
  search and message fields, roomier menus, thinner scrollbars.
- [x] 44. Sidebar and drawn lists: the 16 tabs become a sidebar with five sections (Live, Automation,
  Connections, Data, App) and a Lucide icon per page; lists drawn by hand with roomy rows, a hover highlight
  and a thin scrollbar; the chat scrollbar is flat, without arrows.
- [ ] 45+. Later extras, one phase each, order chosen then (see Decisions).

## Version 1.1.0

- [x] Release notes list every commit since the last tag, grouped by type (not only the pull request).
- [x] Bugs: the chat froze under a user card or any dialog; Community, Accounts and Donations didn't fill
  in; Kick connected twice; the pin and timeout menus always used the first time; a logout, shutdown or
  `kill` looked like a crash (and saved nothing); the Settings file buttons weren't aligned.
- [x] Logs: DEBUG/INFO/WARN/ERROR/FATAL levels in the file and the Log page (colours, level filter, search,
  Debug lines in Settings). A panic logs FATAL and saves the settings and Community before closing.
- [x] Crashes page (read, report on GitHub, delete) and Backups page (a backup at a new version's first
  start, the last 10 kept; back up now, restore, delete).
- [x] User card: banner, account age and picture without a login (Twitch's public web API, kick.com's
  card); badges as pictures, named when pointed at; the chatter's messages live in the chat's own view,
  with its actions (no box to write in); animated emotes (and an option to keep them still). Banners
  without a login for Twitch, Kick (kick.com's channel page) and YouTube (the channel's public page).
- [x] Hover details: pointing at an emote or a badge shows its picture and name. Emote previews load
  the large animated picture on demand and show the provider and channel when known.
- [x] Chat emote completion after a colon or with Tab, using the sending account's catalog.
- [x] Messages of one to three emotes use double-size pictures by default, with a switch in Chat options.
- [x] Emote modifiers, zero-width overlays and cheermotes: 7TV and BTTV zero-width emotes stack on the emote
  before them, FFZ modifiers (`ffzX`, `ffzY`, `ffzW`, `ffzCursed`, `ffzHyper`, greyscale and sepia) transform
  on-screen frames in a bounded cache while keeping animated emotes on the shared clock, Twitch modified emote
  ids keep their suffix, and Twitch cheermotes render animated with their tier bits and colour.
- [x] Pinned messages over the chat, with who pinned them and the time left (Twitch, Kick, YouTube).
- [x] TikTok without a webview: the user's Chromium browser supplies the account through the extension.
  The older DevTools login driver is retired; wry, tao, WebKitGTK and the helper binary remain removed.
- [x] Accounts: the channel to read is on the page, for every platform; Twitch reads someone else's
  channel too, as a moderator (the subscriptions a moderator can't have are left out).
- [x] Accounts, simpler: a platform connects at start by itself once set up (Advanced turns that off);
  the channel box is a button that opens a search (`search.rs`, `ui/find.rs`: Twitch, Kick and YouTube by
  name with picture, followers and live, no login; a pasted link works too) and is empty while reading
  your own channel; community data belongs to the channel it was seen in.
- [x] Community: every column of the users table sorts (click a title, again to turn it around).
- [x] Crash reports carry their context (steps, facts, the system, a trimmed GitHub issue).
- [x] Security: secrets scan on every commit and PR (`dev/scan_secrets.py`), `cargo audit`, least-privilege
  workflow tokens; see SECURITY.md.
- [x] Fixes: switching the Twitch channel while its subscriptions were being made no longer logs a wall of
  "websocket session has already disconnected" errors (the setup stops with its session).
- [x] Faster dev builds: `debug = "line-tables-only"` in `[profile.dev]` (a 114 MB binary, not 150 MB).
- [x] Polls page: Twitch and YouTube polls, Twitch predictions (Kick and TikTok have no API for them).
- [x] Chat effects listed in [CHAT.md](CHAT.md): subs, gifts, raids, rewards, announcements, Kicks,
  Super Chats, memberships and TikTok gifts as event lines; highlighted and first messages marked.

## Version 1.2.0

- [ ] Chat viewer counts: per platform in separate panes, combined with a platform breakdown on hover.

- [x] Releases are titled with their version only (`v1.2.3`), not the merge commit's message.
- [x] Crash reports: only `crash-*.txt` is offered (the trail file `context.txt` once was, again and again);
  a second window starting doesn't take the first, still running, for a crash.
- [x] Everything printed to stderr (by Streamerz, a library, or a program it starts: the file manager, the
  browser) goes to the log (`stderr:` lines, levelled by what they say) and `logs/stderr.log`, not the
  terminal. Opened folders and links don't inherit a forced `GDK_BACKEND`.
- [x] Roles (`roles.rs`): our role in each chat (anonymous, viewer, VIP, moderator, lead moderator,
  broadcaster). Twitch asks at connect (only a moderator may list the chatters), the others know the owner,
  and our own messages' badges update it. EventSub subscriptions, Helix calls (a sub-action that needs the
  owner or a moderator fails with a clear reason instead of a 403) and the chat's hover actions follow it:
  nobody touches the broadcaster or themselves, moderators leave each other to the owner, viewers only
  reply and copy. Accounts says what we are on someone else's channel, and how to get more.
- [x] Chat without a login: a channel set and no account reads it (Twitch over anonymous IRC, `irc.rs`;
  Kick and YouTube already could); the chat box is off, "Message all" leaves it out, no hover actions.
- [x] Community: the platform column sorts and filters (a funnel lists the platforms in the list); both
  only show with more than one platform. The sort header no longer leaves ghost arrows.
- [x] Sub-action fixes found while documenting: OBS state choices in the order the engine reads them, Set
  Channel Tags (it cleared every tag), Update Redemption Status, Kick reward states, Set Channel Game's
  source, Suspicious Status; Ko-fi and Patreon webhooks are checked once their token or secret is set.
- [x] Reference (`docs/reference`): a page for every trigger and sub-action, from what Streamerz does, built
  in and served by the MCP server (`docs`, `docs_search`, `guide`, and in `describe`); a test fails when
  one is missing.
- [x] Scenarios (`scenario.rs`, `tests/scenarios`, [docs/SCENARIOS.md](docs/SCENARIOS.md)): actions tested
  on the engine alone, no window or login, from `cargo test`, `Streamerz --scenario` and the MCP
  `run_scenario` tool.
- [x] Connections that survive a bad network: YouTube retries a failed read on the same page (growing
  waits, a session is given up only after eight in a row) instead of calling the stream ended and joining
  again; Kick pings after a silent minute and reconnects when nothing answers; Twitch EventSub notices a
  socket that stopped sending keepalives; the anonymous IRC reader pings too. Reconnects wait longer each
  time, and an outage logs one line, not one per try.
- [x] YouTube finds the live by itself from a handle (`@name`) as well as a channel id (it only knew ids),
  looks every 30 s, and reads again right after a message is sent from here. TikTok's sending tab opens
  when its chat box gets the focus. TikTok's "stream started" line no longer repeats.
- [x] Twitch chat commands (`slash.rs`, [docs/CHAT.md](docs/CHAT.md)): `/commercial`, `/timeout`, `/slow`,
  `/followers`, `/raid`, `/announce`... typed in the chat box are the Helix calls they stand for, with a
  menu of presets next to the emote button (Twitch's chat only).
- [x] Chat: `/me` lines in italics in the sender's colour, and an `@name` of one of our accounts on a chip
  (light and dark).

- [x] Chat page: no drawn stand-in badges on Twitch (the real pictures come from Twitch's public badge
  service, so a chat read without a login has them too), tooltips that say what a badge or emote is, our
  role known at connect (Kick asks, history says the rest), commands listed in the box as `/` is typed
  (the button is gone), poll and prediction cards and a redone pin card, channel reward lines with their
  price, sent messages shown at once, a desktop notification when a stream ends, and a compact Reconnect
  and Hide chat message when chat is disconnected (Options puts a chat back). Stream end and chat
  connectivity are independent.
- [x] Detected lists (`catalog.rs`): a channel's rewards (Twitch, Kick) and OBS's scenes and sources are
  offered in the editors, and a name can be typed when nothing was found. Reward triggers can name their
  reward. Sub-actions take a reward by name or id.

- [x] No assumed permissions: the role tables that decided which Twitch calls and events were tried are gone;
  Twitch answers, and its answer is shown (refused events are told once). Our role is asked at connect
  (Twitch's moderator list, Kick's user endpoint). Commercials are only offered to affiliates and partners
  (read from the channel). Kick's chat box lists the commands its API can do. Twitch badge pictures come
  from Twitch's public web API and nothing is drawn in their place.

- [x] Rewards and power-ups in the chat ([CHAT.md](docs/CHAT.md)): a message sent with a custom reward has
  it over it (picture, name, price in the channel's own points picture), without a login too (the reward
  list comes from Twitch's public web API, the reward id from the message); automatic rewards and Bits
  power-ups (custom ones fire now) are lines with their picture and price, a gigantified emote is drawn
  big, watch streaks fire and show (EventSub and the anonymous reader's notice), Kick rewards show their
  price (kick.com's reward list) and colour, TikTok gifts their picture and coins. The anonymous reader
  marks highlighted, sub-only, gigantified and animated messages.

## Version 1.4.0

- [ ] Introduce testable boundaries for the features in this version, with Linux and Windows
  platform tests. Migrate existing code incrementally.
- [x] Provide reusable groups containing actions, commands, timers and files, with named variables and
  editable configuration shared by their items. Users can create, edit, export, import and configure
  groups in the UI. Use group variables for shared configuration instead of template-specific configuration packages.
  Keep Streamer.bot exports compatible. Groups can be created, renamed and deleted, and have optional
  embedded PNG or JPEG icons addressed by SHA-256. Include icons and group variables in exports; merge
  imported variables by name. Expose group management, icons and import/export through MCP.
- [ ] Introduce testable service boundaries for OBS and Spotify so their connectors can be replaced
  without changing action behavior.
- [x] Create a configurable subathon example using the general group tools, with an HTML overlay receiving timer updates from
  Streamerz. Twitch subscriptions and Streamlabs donations add configurable time per subscription and currency
  unit in one configured currency. Cap remaining time at the configured maximum; start on installation,
  provide a manual reset, and pause the countdown while Streamerz is closed.
- [x] Add an opt-in Spotify connection to read what is playing and add tracks to the Spotify queue.
  Song requests accept song names or Spotify links. Streamerz does not play Spotify audio. Use an
  explicitly marked Streamerz-specific action for the song request template; it does not run in
  Streamer.bot and must be preserved on export.
- [x] Improve Spotify connection reliability and make song requests easy to build with Streamerz's
  actions and templates. Use existing commands and triggers for permissions and cooldowns, and expose
  Spotify operations through actions and MCP. Keep the integration opt-in without unnecessary polling.
  Song requests follow Songify (https://github.com/songify-rocks/Songify): a group with settings
  (who can request, limits, blocks, skipping, replies), commands for `!sr`, `!song`, `!next`, `!queue`,
  `!pos`, `!remove`, `!skip`, `!voteskip`, `!play`, `!pause`, `!vol`, `!songlike` and `!bansong`, and the
  Spotify icon. A request goes to Spotify's queue at once; a request taken back is skipped when it plays.
- [ ] Expand Spotify triggers and sub-actions, with Spotify under Integrations and countdown actions
  under Core/Timers. On Windows, read local Spotify media sessions without an API login and make the
  local-only limitations clear. API-dependent operations require an authorized account.
- [x] An MCP page (App section) listing the AI agents installed here (Claude Code, Codex, OpenCode, Gemini
  CLI, Antigravity, Cursor, Windsurf, VS Code, Copilot CLI, Claude Desktop, Qwen Code, Kiro, Crush, Amp,
  LM Studio), found by their command or folder. Adding Streamerz writes its MCP server into the agent's own
  config file (nothing else in it changes; a file it can't read is left alone); a development build adds
  `streamerz-dev` with its address. Open chat starts a terminal agent in the user's terminal (no terminal
  inside Streamerz) in a folder with notes for it. Read only when the page shows; MCP tools `agents`
  and `agent_setup`.
- [x] Overlays: an overlay is an `.html` file in an action group (so it exports and imports with the group),
  served on the HTTP server's port at `/overlays/<group>/<file>` (index at `/overlays`), with Streamerz's
  script added to the page: `streamerz.settings` (the group's settings), `streamerz.on(topic)` and
  `streamerz.event("Source.Type")`, fed by server-sent events on the same port (no new port, thread or
  timer; a page that asks for nothing connects to nothing). Built-in topics `viewers` (per platform and
  total; polled only while a page listens) and `ad` (Twitch ad breaks); any other topic by the Streamerz-only
  Overlay sub-action (99880) or the MCP tools `overlays` and `overlay_publish`. Files dialog: Copy URL and
  Save as page (a copy with the script inside, for a local file in OBS). Templates: Ad break overlay and
  Viewer counter overlay. See `docs/OVERLAYS.md`.

## Development isolation

- [x] Production always uses the global configuration and permits only one running production instance.
  Use an OS-held lock released on exit or crash, independent of network ports. Development instances do
  not take this lock. Migrate existing chosen or portable configurations without losing data.
- [x] Each development instance clones the global configuration into its own private OS temporary
  directory, including the related data needed to use it. Never write production files or keychain items.
  Keep credentials usable without changing production secrets; do not log or commit them. Clean up on
  normal exit and remove stale directories safely after crashes. Fail closed if isolation cannot be set up.
- [x] Development builds identify themselves with the Git commit hash and a dirty marker, use the DEV
  logo, and report their temporary configuration path. Releases retain their release version and logo.
- [x] Disable automatic live connections and actions in the development clone. Allow multiple development
  instances with separate local ports and identifiers, without changing production settings. Make deliberate
  live testing possible from the development instance.
- [x] Cover isolation, concurrent instances, cleanup, production locking, and version identification
  with tests. Check the DEV UI at narrow and wide sizes and run the smoke test.
- [ ] Verify migrated and development logins with the real keyring, and test the workflow on Windows.

## Feature audit

- [x] Consolidate the UI, UX and newcomer reviews into
  [the 1.7.1 UI and UX proposal](docs/UI-REVIEW-1.7.1.md), correcting conflicting findings and click counts.
- [x] Agree the [1.7.1 UI scope](docs/UI-REVIEW-1.7.1.md), including related fixes found during
  implementation. Keep the current version branch open.
- [ ] Phase A (R-01 through R-05): shared controls, Chat, command creation, dialogs and empty states.
- [ ] Phase B (R-06 through R-12): Accounts, overlays, action authoring/results, health, timers and templates.
- [ ] Investigate extension installation, connection, pairing and version detection; expose reliable
  evidence and actionable guidance without confusing an unavailable check with a missing extension.
- [ ] Phase C (R-13 through R-15): settings, localization, responsive controls and recovery.
- [ ] Verify all phases with regression tests, narrow/wide UI screenshots, platform checks and hidden
  memory/CPU measurements. Record commands, results and unavailable checks in `docs/TESTING.md`.

- [ ] Review [the feature audit and proposed sequence](docs/FEATURE-AUDIT.md), verify its findings against
  the implementation and real services, and agree priorities before adding implementation phases.

## Memory investigation and storage

- [x] Add an opt-in aggressive Memory Saver policy, applied after restart. Disable Community tracking
  and loading, credits, retained chat, recent chatter facts in RAM, downloaded images and emote catalogs.
  Preserve existing Community files untouched. Keep commands, connections and triggers enabled.
- [x] Keep Kick random users exact for the session with chat history off or Memory Saver on. Store
  Kick identities in session-only disk buckets and clear them on exit and the next start.
- [x] Keep exact First Words behavior using session-only disk buckets in Memory Saver. Do not evict
  speakers and accidentally repeat First Words. Reset by platform or globally, and clear on clean exit.
- [ ] Measure this mode with First Words under sustained 1,000 messages/second and a 25,000-message
  burst, verify restart and file preservation, and document the remaining obstacles to a 100 MB ceiling.
  [Current traffic measurements](docs/MEMORY-SAVER.md); long interactive image and card testing remains.

- [x] Compare memory strategies individually and together using measured RSS, CPU time, latency,
  write volume and restart integrity. Prefer lower RAM when extra processing helps. Target sustained
  1,000 messages/second and test an unthrottled 25,000-message burst; report whether 1 to 2% of one CPU
  core is met, rather than assuming it. Keep all user records and statistics.
  [Results and applied changes](docs/MEMORY-EXPERIMENTS.md): compact records and borrowed streaming
  saves selected; record-level compression rejected. The one-core CPU target remains unmet.

- [x] Measure synthetic chat growth and reclamation with native process metrics and allocation traces,
  separate repeated users from distinct users, and document cache ownership and cleanup in
  [docs/MEMORY.md](docs/MEMORY.md). Add a reproducible isolated development harness.
- [x] Retention decision: keep all Community records and statistics across restarts. Reduce the resident
  working set instead of automatically deleting inactive users.
- [x] Remove full Community save copies and linear identity lookup. Index credits without duplicating
  names, avoid cloning unmatched commands, and retain the JSON format, save frequency and unknown fields.
- [x] Transfer only displayed Community columns to the UI, release rows on page leave and hide, and
  check refill, cards, sorting, filtering, narrow/wide screenshots and the smoke test.
- [ ] Reduce the remaining processing and full-snapshot write volume. The sustained 60,000-message
  test delivers 1,000 messages/second with stable RAM, but uses 37.08% of one core and issues about
  6 GB of logical writes. Do not weaken save guarantees or drop events to hide this cost.
- [ ] Agree indexed disk storage and migration, then load historical Community records on demand.
  Compare compression, CPU, allocated disk space and RAM before selecting the format.
- [x] Prevent queued refreshes and late image results from refilling hidden presentation storage.
  Test stale image rejection and ready-pixel cleanup; repeat the full smoke regression.
- [ ] Bound image pipeline bytes and pending work, review other cache lifetimes, and verify reclamation
  after expiration, hide, disconnect and cancellation with realistic image and action workloads.
- [ ] Complete Windows and real Twitch + OBS profiling. Linux release-profile synthetic, restart,
  sustained SSD, allocation, and UI reclamation comparisons are recorded in the experiment report.

## Version 1.5.0

- [x] Twitch standalone GIF messages: show the animated picture below the sender in live chat and history,
  with the title as fallback.
- [x] Active emote-only and slow modes above the composer, with the platform named in combined chat.
- [x] TikTok sending through the user's own browser. The Streamerz for TikTok extension
  (`assets/tiktok-extension`, loaded unpacked from the folder Streamerz writes next to `streamerz.json`)
  connects to the WebSocket server on `/streamerz/tiktok`: only its fixed extension ID and the pairing
  token are accepted. The route does not exist before setup. Chat, SendMessage and sub-action 43001 use
  the browser account. MCP tool `tiktok_bridge` manages setup and login.
- [x] TikTok convenience: replace separate logins with the extension's account, preserve the chosen
  channel during migration, and use browser session cookies only in memory for authenticated reading.
  Search channels through the extension from the picker and MCP `search_channels`. Use an offscreen
  frame instead of a pinned tab, recover discarded contexts, distinguish loading, ready and login states,
  and never automatically retry a send with an ambiguous outcome. Keep public reading independent.


- [x] TikTok account audit: one account in the chat popup, profile pictures across Accounts and chat,
  signed channel-picture lookup, handle-based mention replies and suggestions, and TikTok in Message all.
  Retire obsolete account-selection form fields and profile migration; preserve imported action data.
  Hide internal sticker IDs in tips and fallback text, and prevent unsupported native sticker sends.
  Refresh account pictures on change without continuously redrawing an idle popup.

- [x] TikTok capability audit: receive message deletions, user-history deletions, pins and pin
  cancellations; report pause/resume without dropping chat. Expose observed state and development
  event injection through WebSocket requests. Recover room lookup through the browser after a public
  lookup failure, accept pasted LIVE links, and reject oversized messages before clearing the draft.
  Reuse the browser device cookie, recheck signing state when reopening setup after a transient error,
  and never replay a send. Keep validation notices readable when the window is resized.

- [x] Repair TikTok browser setup: reuse the existing browser profile and window, keep the
  dialog open, preserve development pairing in a stable cache, and open login when required.
  Verify running-browser reuse, cold start, pairing, login and narrow/wide layouts with
  `dev/tiktok-setup.py`. Browser-controlled extension installation remains a manual step.

## UI and UX review

The agreed scope is to fix the issues cited in the UI/UX reviews and verify the affected screens.
There is no per-page score threshold or repeated scoring requirement.

- [x] Inventory pages and major dialogs using independent code and visual reviews.
- [x] Complete the cited shared-control, page-layout, state, accessibility and workflow fixes.
- [x] Verify affected pages at narrow and wide sizes, including relevant populated, unavailable,
  error, context-menu, cancellation and validation cases. Cover fixed bugs with regression checks.
- [x] Run the smoke suite, formatting, clippy and relevant tests. Record comparable hidden memory
  and idle CPU measurements, and state any live-service or Windows verification limits plainly.
- [x] Commit locally and report the completed checklist. Keep the version open until asked to close it.

## MCP verification and usability

- [x] Check every advertised tool's schema and dispatch, and repair missing routes.
- [x] Validate arguments, bound connection waits and report protocol errors.
- [x] Exercise all 51 tools through stdio on an isolated dev instance, including
  authoring round trips, exports, group settings and unavailable integrations.
- [x] Document setup, offline testing, replacement semantics and service limits in docs/MCP.md.
- [ ] Before closing the version, test configured live-service success paths and record
  the required hidden RSS and idle CPU measurements.

## Trigger configuration and documentation

- [x] Inspect the misleading trigger editor hint, built-in reference access and TikTok gift
  configuration/catalog pipeline. Findings and proposed sequence are in
  [docs/TRIGGER-DOCUMENTATION-AUDIT.md](docs/TRIGGER-DOCUMENTATION-AUDIT.md).
- [x] Inventory every registered trigger and sub-action, review shared authoring and execution
  paths, and organize simple user-facing ideas by family. The proposed packages and acceptance
  workflows are in [docs/AUTOMATION-IDEAS.md](docs/AUTOMATION-IDEAS.md), with a reproducible
  [per-type inventory](docs/AUTOMATION-INVENTORY.csv).
- [x] Deliver honest picker availability and shared in-app Help with explicit form states.
  Every reference has Fields and Arguments, plus When for triggers, checked by a regression test.
- [x] Add reusable identity-preserving selectors, starting with dynamic TikTok gifts.
  Discovery uses the current room and paired browser while live, else TikTok's public list (decision
  changed in 1.6.0: a gift form needs no live); channel/account changes invalidate the list.
- [x] Simplify supported forms with task-specific fields, human units and value insertion.
  Keep imported values and unknown fields intact; hide options with no runtime effect.
- [x] Share live-event matching with previews and report actual step outcomes.
  Gift previews use the live matcher; history distinguishes reported failures and skipped steps.
- [x] Build the selected workflows as editable recipes using the general group/template tools.
  Thank TikTok gifts and Reward shows an OBS source start disabled until configured.
- [x] Use completion delivery for new gift triggers and retain legacy update delivery when absent.
  Select one exact gift ID or any gift. Inclusive coin bounds use cumulative quantity times unit
  value; zero means unbounded. Separate triggers remain alternatives and can queue separate runs.
- [ ] Before closing the version, verify gift discovery and matching on a real live, native Windows
  behavior, and hidden Twitch + OBS RSS and idle CPU. Fixture and isolated UI checks are recorded in
  [docs/TESTING.md](docs/TESTING.md); disconnected measurements do not establish the connected budget.

## Open points (decide when the phase starts, ask first)

- Points: its sub-actions are new in Streamer.bot 1.1.0, unreleased (1.0.7 is the latest). When it's out,
  read the type codes and the point definitions' format from it, then add them.

- Cron trigger: new in Streamer.bot 1.1.0. When the real Streamer.bot is updated, read its type code and
  fields from the metadata, then add it (and a small cron parser).
- OpenSSL costs ~1.9 MB of hidden RSS on Linux (mapped at start, even unused). If that matters, ask
  about rustls or loading TLS lazily.
- Phase 5: imports of old export versions (v3/v10: sub-actions under `actions`, random groups in
  `actionGroups`) need upgrading to the v24 shape. Check how Streamer.bot upgrades them, and ask.
- Phase 3: user data growth (users seen, user globals) inside the one JSON file. If it gets big, ask
  before splitting.
- Phase 10: Kick Pusher app key and chatroom id lookup (kick.com's v2 channel endpoint may sit behind
  Cloudflare). Check, and fall back to the official API ids.
- Phase 13: integrations whose only transport is Streamer.bot's website relay.

## Windows and notification improvements

- [ ] Bring the existing production window forward on a second launch, on Linux and Windows.
- [ ] Add a notification dialog for login expiry, updates, stream endings and automation toasts, enabled by default.
- [ ] Investigate free trusted signing and SmartScreen reputation for Windows releases.

- [ ] Prepare SignPath Foundation onboarding, Windows metadata and a verified signed artifact flow that preserves build reuse.

## Version 1.6.0: review and cleanup

- [x] Carry pending work onto one version branch, without pushing or opening a PR.
- [x] Require local CI/CD verification before pushing, with a report of unavailable checks.
- [x] Review pending changes and remove only material proven unused.
- [x] Share repeated logic without changing behavior or adding runtime work.
- [x] Run local CI checks, scenarios, packaging and hidden-display smoke (limits in docs/REVIEW_1.6.0.md).
- [x] Record removal evidence, validation results and remaining platform/service limits.
- [x] Stream page (Live), a card per platform: the title on every platform at once or on the ones picked, category on Twitch and
  Kick, tags on Twitch, Kick and YouTube, YouTube's description and thumbnail (title, description and tags in
  one videos.update), ad breaks on Twitch, Kick and YouTube, and on Twitch a stream marker, a clip and
  snoozing the next ad. Every platform set up is listed with what it shows now (a moderator sees the owner's
  title, category and tags, read by the channel) and why it can't be changed: Twitch and Kick let only the
  channel owner change them. TikTok's title belongs to a live and can't be read back; YouTube's description
  and tags aren't read back either (reading them costs API quota), so their fields start empty. Forms got
  placeholders and a Browse button with an image preview (the thumbnail).
- [x] Actions page readability: an action's row shows its first trigger's logo or icon, its sub-action count
  and, on hover, what runs it; trees show platform and app logos. The trigger and
  sub-action picker got its search box back to its height (it took half the dialog), Expand and Collapse
  all, a description panel with the logo, path and the values a trigger gives, and Cancel and OK in the
  footer (no Close under them). Every form moved its "(blank: any)" hints into the empty boxes, and
  trigger forms list the values they give.
- [x] TikTok gifts without a live: the gift form loads TikTok's public gift list (no login, no live, in the
  app's language) when it opens with none; while live with the browser account, Refresh loads the live's own
  list. Gifts are picked from a picture grid (`controls/gallery.rs`): picture, name and price, the details
  on hover, search, "Any gift" first, a reload icon; the id stays in Edit JSON. A gift trigger saves its
  gift's name beside the id (`giftName`), so its row reads "Gift (Rose)" before any list loads.
- [x] Linux packages that update with the system: from the one Linux build, the program alone
  (`Streamerz-linux-x86_64`, it updates itself like the exe), .deb, .rpm and Arch packages (nfpm) and a
  Flatpak (runtime `org.freedesktop.Platform` 26.08, made without the SDK), with the AppImage
  (`dev/packages.sh`). The release signs an APT, a DNF/zypper, a pacman and a Flatpak repository with one
  key and puts them on GitHub Pages (`dev/publish-repos.sh`); the .deb and .rpm add theirs, the .flatpak adds
  its remote. Updates of those come from the system: Streamerz looks only when Check now is pressed. In
  Flatpak, settings stay in the host's `~/.config/streamerz` and host programs start through
  `flatpak-spawn --host` (`src/sandbox.rs`); Process Started/Stopped can't see programs outside it.
- [ ] Keep the version open for further requested changes.

Version 1.6.0 decisions: speech and voice control are retired. Browser discovery and extension-store
publishing stay in scope. Unmapped sub-actions keep the JSON editor until their form fields have
explicit types; never guess widget types from field names.

Protected-folder updates retain elevation, with private installation staging and encoded Windows
commands. Packed Windows file notifications are parsed without assuming four-byte record alignment.
The version remains open; release blockers are tracked in `docs/REVIEW_1.6.0.md`.

## Templates and overlays

Shareable templates with overlay pages. The design, the page API and the agreed decisions are in
`docs/TEMPLATES_PLAN.md`; the version it ships in is the owner's call.

- [x] 1. Files on disk: a group's files live in `groups/<folder>/` beside the settings (not inside
  `streamerz.json`), in folders (`img/wheel.png`), moved there once at start. Pages are served from disk in
  pieces, with `Range` and `ETag`. Exports carry the contents; the development copy and a settings move take
  the folder along. `group_meta` returns contents only with `files=true`. Backups hold the settings only: a
  deleted group's files don't come back with a restored backup.
- [x] 2. Pages call back: `POST /overlays/call` with the page's token (`run`, `say`, `set`, `get`, `publish`,
  `log`), and the group's `permissions` (`chat.read`, `alerts.read`, `chat.send`, `actions.run`, `values.write`). `run` reaches the group's own actions only.
- [x] 3. Feeds: `onSettings` (a group's values, sent when they change while a page listens), `countdown`,
  `chat` and `alerts` (the Chat page's own lines and events: the name's colour, the badges and the emotes of
  every provider already found, also the messages sent from Streamerz, and follows for the alerts), `song`
  (title, artist, album, cover, length and place, from the Spotify app of this computer, watched only while
  a page listens, with no login and no timer). The chat and the alerts need the group's permission.
  A page has one WebSocket on the HTTP port for all of it (a browser keeps only six server-sent event
  streams open to one address, so the seventh page in OBS would wait forever). `streamerz.line`, `words`,
  `avatar`, `logo`, `icon` and `position` draw and fetch what most pages need; `/overlays/-/` serves the
  program's own logos, badges and icons. A topic's value from before a page opened is marked, so a page can
  act on a change only.
  The subathon page uses `countdown` instead of its own WebSocket client. Not yet: alerts as numbers
  (amount, months); with the memory saver on there is no chat to send; players other than Spotify.
- [x] 4. Setting kinds: `color` (a picker with a palette and hue, saturation, lightness and opacity),
  `slider` (`min`, `max`, `step`), `lines`, `font` (the fonts installed here, narrowed by typing), `file`
  (one of the overlay's files filtered by `accept`, a file of this computer copied in, or a web address;
  a page gets the address to load), `platforms` (a check box with the logo of each), `action` (one of the
  connected actions) and `list` (rows of typed `columns`, a row a line, cells between bars); a `section`
  heading, `description` as a tip on the label, and `showIf`. A file put in the folder by hand is served at
  once and listed at the next save or Refresh; a save never deletes a file it did not list.
- [x] 5. Manifest and the `.streamerz` file (`package.rs`, `zip.rs`): a group says what it is in
  `Meta.template` (id, version, author, link, picture, pages with their size, what it needs). The file is a
  zip of `template.json`, `actions.json` and `files/`. Before anything changes the import says what the file
  holds, what its pages may do, the programs it runs and whether it is new, an update (found by its id,
  under the name the group has here; values already set stay) or replaces a group of that name. Share checks
  name a missing version, author or description, pages not listed, links to files that are not there,
  permissions used but not asked for (and the reverse), and text that looks like a login. A file or an
  `https` address imports. MCP: `template_check`, `template_export`, `template_inspect`, `template_import`.
  Not done: keeping both when a different group of the same name is here (it is replaced, and the question
  says so); an update leaves actions the newer file dropped.
- [x] 6. OBS: Add to OBS creates a browser source of the page's size in the scene on air (one of the same
  name is pointed at the page again), and a dock page shows its steps with the address copied. Tried
  against a real OBS: the source is made at the page's size, a second press doesn't double it, and the page
  is live inside OBS.
- [x] 7. Overlays page (`core/overlays.rs`, drawn by the shared list and form): every page with its group,
  kind, whether it is in use and its address. Above the list: Examples, Import, New overlay, Guide, Refresh.
  Under it, a strip of icon buttons for the selected page: Add to OBS (the dock steps for a dock page), Copy
  URL, Open in browser, Test (made-up chat, events, a TikTok gift and a song to that overlay's open pages
  only, the next ones at each press, plus what the template's own `test` adds), Settings,
  Page and permissions, Open folder, Export, Delete.
- [x] 8. Develop mode: a saved file loads the overlay's open pages again (its folder is watched by the
  system while a page is open, no timer), a page's own errors go to the Log with the line of the file,
  **Inspect** shows the open pages, what each listens to, what was sent to them and what they logged, and
  a new overlay gets `streamerz.d.ts` (also at `/overlays/-/streamerz.d.ts`, checked against the script).
  `streamerz.testing` tells a page that what it handles came from Test.
- [x] 9. Examples as bundled files (`assets/examples`, `examples.rs`, checked by `dev/test-examples.mjs`).
  All 19 examples are bundled: Clock, Subathon, Viewer counter, Ad break, Now playing, Chat overlay,
  Flying chat, Alerts, Emote wall, Top gifters, Credits roll, Song request queue, TikTok gifts, Poll,
  Prize wheel, Chat dock, Goal bar, Starting soon and Buttons dock. The old Rust Subathon builder is
  gone. Its four actions keep the countdown with the page closed and count community gifts once.
  Top gifters uses persistent values written by actions and a Period setting. Credits reads
  GetCredits once; Emote wall caps active images and handles moderation. Song request queue reads
  `songrequests.queue` (or a custom published topic); request operations and the existing local media
  watcher refresh it without a queue poll or an extra task. Every new example has scoped Test data,
  live settings, browser checks and narrow/wide screenshots.
- [x] 9b. Overlays and actions: an overlay is not a group of actions. Only a group with actions, commands
  or timers is listed in Actions; one with the name of an overlay is connected to it (a chain on both
  pages), and deleting it keeps the overlay (the question says so). Connect to actions and Disconnect on
  the Overlays page. Alerts for pages carry `kind`, `trigger` and `args`; `streamerz.actions()` lists the
  connected actions.
- [x] 9c. No window needed: the request `StreamerzOverlay` (`list`, `read`, `save`, `delete`, `test`,
  `inspect`, `obs`, `connect`, `disconnect`, `examples`, `add_example`, `shot`) and the MCP tools
  `overlay_read`, `overlay_save`, `overlay_delete`, `overlay_test`, `overlay_inspect`, `overlay_shot` (a
  PNG of a page from a headless browser of this computer, with its console and errors),
  `overlay_add_to_obs`, `overlay_connect` and `overlay_examples`.
- [ ] 9d. Move the existing Song requests (Spotify) action builder from `src/templates/songs.rs` to
  bundled files last, as specified in `docs/TEMPLATES_PLAN.md`. Its queue display is already bundled.
- [x] 10. Guide and MCP tools: Guide opens `docs/OVERLAYS.md` from Streamerz itself (`/overlays/-/guide`,
  drawn as a page), the MCP tool `guide` gives the same text, and a test fails when the guide misses a call
  of `window.streamerz`, a permission, a kind of setting, a folder of pictures or an example.
- [ ] 11. Close: full smoke, `dev/test-overlays.mjs`, hidden RSS and idle CPU before and after, Windows check.

### OBS stream outputs

Scope: discover and control outputs through the backend and MCP. Keep Accounts and the current
Stream page unchanged. Plugin installation for compatibility testing is allowed; tests use isolated
OBS settings and local destinations.

- [x] Discover the main stream, canvases, Aitum Stream Suite stream destinations, Aitum Multistream,
  Aitum Vertical's default canvas stream and the Multi-RTMP websocket fork. Generic OBS service outputs
  are a fallback for instantiated outputs. Keep unknown state distinct from stopped, reject duplicate
  names and report missing APIs. Platform names inferred from output names are hints, not verified links.
- [x] Start and stop explicit output IDs per OBS connection. Confirm a selected main stream before
  starting extra destinations and stop it last. Never start an unselected main stream. Report each
  result, including plugin rejection and queued requests that have not confirmed a live state.
- [x] Expose `obs_outputs` and `obs_outputs_control` through the authenticated `StreamerzOutputs`
  request. Discovery reuses connected ports, reads no plugin files and adds no background work.
- [x] Verify adapters with unit tests and isolated real OBS/plugin tests, recording platform limitations
  and commands in `docs/TESTING.md`. `dev/test-obs-outputs.py` verifies ten live scenarios through the
  backend with local video receivers: stock, Suite horizontal/vertical, Vertical, Multistream
  horizontal/vertical, the Multi-RTMP websocket fork, reconnection and a shared encoder without main.
  Suite tests keep obs-browser enabled and verify actual local-page pixels before streaming. Clean
  profiles pass `--no-first-run` to avoid Chromium's first-run startup flow. The normal OBS keeps Suite
  disabled because it conflicts with the older Aitum plugins. The backend retains confirmed
  Multistream stop state, handles vertical runtime names and reconnection, and deduplicates canvases
  and RTMP runtime objects. Linux tests, Windows type-check, workflow lint and audit pass (audit has
  eight maintenance warnings). The history scan records exact fingerprints for three already-redacted
  legacy benchmark commits; new paths and all credentials remain blocked, with eight regression tests.

## Version 1.9.0: Stream page study and rework

The study and its findings are in [docs/STREAM-PAGE.md](docs/STREAM-PAGE.md).

- [x] Study what Twitch, Kick, YouTube and TikTok let the page read and change, at what cost and how
  fresh, against the real channels.
- [x] Live state on every card (since when, viewers), Ads, snooze, marker and clip off while off air.
- [x] Titles, categories and lives pushed by Twitch and Kick update the page at once; platforms read
  and changed side by side; YouTube through the Data API with description, tags, category, privacy
  and stream health, paced for quota.
- [x] Kick tags from the live and its missing ads permission said; TikTok's title from the room.
- [x] Unchanged values aren't sent again.
- [x] Tests on real platform answers, `platform_api` (MCP) and `dev/stream-check.mjs` against the
  real channels.
- [x] Expand the editors: YouTube category/privacy; Twitch language, branded content and editable
  content labels. Preserve unrelated metadata and skip unchanged options. Add a combined live/viewer
  summary and an Accounts route for Kick's ads permission notice.
- [x] UI crashes are visible: renderer logs and panics reach the unified log, the window restores itself
  (twice a minute at most) with a banner, and a crash loop pauses. Every failure is a `StreamerzError`
  with title, description and recommendations, shown by one shared control ([docs/ERRORS.md](docs/ERRORS.md)).
- [ ] Owner live acceptance on each platform (`dev/stream-check.mjs` and the checklist in
  `docs/TESTING.md`), deferred at the owner's request. The owner will record the results after testing.
- [ ] Measure hidden RSS and idle CPU with Twitch and OBS connected before closing the version.

## Version 1.10.0: platform tools and sub-action UX

Agreed on 2026-11-14: more tools and more control for the user, with the editor's UX as the focus. One
version holds it all. New platform permissions are asked only when a tool needs them (nobody is logged
out). Streamerz-only sub-actions that work on every platform sit beside the per-platform ones. TikTok
moderation waits for a live test in a later version.

Streamerz-only codes (kept on export, skipped by Streamer.bot, said so in their description):
99450-99499 TikTok, 99500-99599 Twitch, 99600-99649 Kick, 99650-99699 YouTube, 99700-99706 the
moderation workspace's cross-platform moderation (`docs/MODERATION-FEASIBILITY.md`), 99720-99739 every
platform, 99740-99749 Discord, 99750-99779 OBS Studio. Names follow Streamer.bot's (`TwitchDeleteChatMessage`, as its C# method is called).

### Sub-action editor UX (every sub-action, old and new)

- [x] Who: one shared field for the user a sub-action acts on: "Who started this" (the default), "The
  user named in the command" or "Someone else" (typed, with Insert value). It saves the same field and
  text as now (`userLogin`, `%user%`), so exports to Streamer.bot keep working; a value it doesn't know
  shows as "Someone else".
- [x] Which message: one shared field, "The message that started this" (the default, `%msgId%`) or
  "Another message" (typed). Reply, pin, unpin, delete and TikTok's pin use it.
- [x] No raw ids or codes: YouTube's Broadcast is the live one unless another found one is picked,
  its User ID is Who; Kick's cost Operator is Set, Add or Subtract; its category Source a choice; reward
  colours use the colour field; every duration takes human units.
- [x] Values: each sub-action that gets something declares the values it adds (name, meaning,
  example). The picker shows them like a trigger's, and Insert value offers them in the sub-actions
  after it.
- [x] Test: the selected sub-action has Test (button and right-click menu). It runs only that step with
  the action's sample values and shows what happened and the values it added. Dev mode keeps chat and
  moderation from leaving, as it does now. MCP `run_subaction` does the same.
- [x] Ready or not: the picker greys out what can't run now with the reason (not logged in, needs more
  permissions, partners only), and the editor shows the same notice with the button that fixes it
  (Accounts, Reconnect).
- [x] Picker: platform groups wear their logos, the every-platform group comes first, and search knows
  other words for the same thing (delete, remove, purge; mute, timeout; kick, ban).
- [x] Every new field and the existing platform ones are translated, with a tip. Done for every form
  (labels and choices are `field.*` keys, a test keeps it so); the tip is the field's line in its
  reference, which is English. The sub-actions' own names are still English.

### Every platform (Streamerz-only)

Where: "The platform it came from" (the default) or the platforms ticked (check boxes with logos). A
platform that can't do it is skipped with a log line, and its box is greyed with the reason.

- [x] Send Message, Reply to Message, Delete Message, Pin Message, Unpin Message
- [x] Timeout User, Remove Timeout, Ban User, Unban User
- [x] Set Stream Title, Set Category, Get Stream Info (live, uptime, viewers, title, category)
- [x] Shoutout (Twitch's shoutout, a message elsewhere), Get User Info for Target

### Twitch, with the permissions it has

- [x] Delete Chat Message, Purge User (a 1 second timeout), Send and Pin Message, Send Whisper
- [x] Unique Chat, Non-Moderator Chat Delay, Get Chat Settings
- [x] Approve AutoMod Message, Deny AutoMod Message, Get Unban Requests, Resolve Unban Request
- [x] Get Moderators, Get VIPs, Is Subscribed (with the tier)
- [x] Get Clips for Target (random, latest or most viewed; featured only), Get Stream Info
- [x] Get Hype Train, Get Creator Goals, Get Bits Leaderboard
- [x] Set Content Classification Labels, Set Stream Language, Set Stream Delay
- [x] Create Reward, Delete Reward

### Twitch, with more permissions (asked when needed)

- [x] Accounts says "More permissions available" with one Reconnect button; the new scopes are asked
  only then. A sub-action that needs them says so and opens it.
- [x] Add Blocked Term, Remove Blocked Term, Set AutoMod Level, Set Bot Chat Colour
- [x] Block User, Unblock User
- [x] Get Schedule, Add Schedule Segment, Cancel Schedule Segment, Set Vacation

### Streamer.bot sub-actions not run yet

COVERAGE.md had them ticked; `engine::supported` skipped them (a test now reads COVERAGE.md and fails
when a ticked sub-action isn't run).

- [x] Twitch rewards: Configure Rewards (203), Reset Reward Counter (209), Reset Reward User
  Counters (210), Set Group Enabled State (211), Set Group Paused State (212)
- [x] Twitch Guest Star (520-531). Twitch still calls this API beta: test it live first.
- [x] Kick rewards: Configure (35104), Reset Counter (35109), Reset User Counters (35110), Set Group
  Enabled State (35111), Set Group Paused State (35112)
- [x] Set Cost (202) and Kick's: Add and Subtract act like Set today.
- [x] Get Latest Follower (507) and Get Latest Subscriber (509) set only the total today: add the
  latest one's name, id and time.

### Rewards page

Streamer.bot keeps reward counters and groups itself; Streamerz has neither, so the reward sub-actions
above need them.

- [x] Counters: each redemption counts per reward and per user (saved), and the Reward Redemption
  triggers (Twitch, Kick) give `counter` and `userCounter`, as Streamer.bot does.
- [x] Groups: a reward belongs to at most one group, by name.
- [x] A Rewards page (Twitch and Kick, platform logos): a row per reward with its switch, title, cost,
  group and counter; New reward, Edit, Pause, Reset counter, Group and Delete, the same in the
  right-click menu. A reward Streamerz didn't create is shown read only, with the reason (Twitch and
  Kick let an app change only its own rewards).

### Kick (public API)

- [x] Delete Chat Message (`kick::delete_message`, which the chat already uses)
- [x] Accept Redemption, Reject Redemption, Create Reward, Delete Reward
- [x] Get KICKs Leaderboard, Get Stream Info, Remove Channel Tag
- Kick's public API has no chat modes, moderators, VIPs, pins, raids or polls: not done.

### YouTube (Data API, the permission it has)

- [x] Delete Message (first check that InnerTube's message ids are the Data API's), Unban User (for
  bans Streamerz made: the ban id is kept), Add Moderator, Remove Moderator
- [x] Set Tags, Add Tag, Remove Tag, Clear Tags, Set Category, Set Privacy, End Stream
- [x] Get Broadcast Info, Get User Info for Target, Add Random Users
- The Data API has no chat modes and no pinning: not done.

### TikTok

- [x] Add User to Group, Remove User from Group, User in Group, Add Random Users, Get User Info for
  Target (from what the chat has seen)
- [x] Mute, Unmute and Remove from LIVE (block) from the chat, 1.12.0 (live test pending).
- Later, its own version: Add Moderator, Remove Moderator (TikTok's web has no Delete Comment). Each is captured from TikTok's own request on the user's live, acting only on a second test
  account, never on viewers.

### Chat page

- [x] Delete on YouTube lines; Unban, Mod and Unmod for YouTube on the user card.
- [x] AutoMod's held messages show in the chat with Allow and Deny (Twitch).

### Close

- [x] MCP: every new sub-action through `describe` and `run_subaction`, with tests.
- [x] Unit tests per sub-action (request shape, values added, skipped platforms).
- [ ] Live tests on the real Twitch, Kick and YouTube channels; smoke in English and pt_BR; Windows
  type-check; hidden RSS and idle CPU before and after.

### Approved from the second list (2026-11-15: "implement all of those")

Done here (each with scenarios, reference pages and both languages):

- [x] Fetch URL: POST, PUT, PATCH and DELETE with a body and content type; `httpStatus` and `httpOk`.
- [x] Countdown: subtract, set, pause, resume, toggle and get (a pause survives a restart).
- [x] Discord: rich embed, edit and delete a message, upload a file, threads and forum posts.
- [x] OBS Studio: move, size, rotate and crop a source; volume with a fade; audio monitor; Studio Mode,
  preview scene and its transition; the transition and its length; virtual camera; split recording;
  hotkey by name; profile and scene collection; the last replay's file; filter and input settings;
  show a source for a while.

Kept for later in this version, in this order:

- [x] Twitch: Check AutoMod Status, Get Shared Chat, Get Channel Info for any channel, Get Latest Video,
  Chat Mode for a While (puts the chat back after the time).
- [x] Twitch: Create Clip's title and duration, and Create Clip From VOD (99545, Twitch's
  `videos/clips`, with the `channel:manage:clips` permission asked under More permissions). Sending to
  this chat only in a Shared Chat is out: Twitch takes `for_source_only` only with an app token, which
  needs a client secret a desktop program can't keep.
- [x] Core / Text and Data: regex match and replace, change text, split, JSON value, counter, cooldown gate,
  format duration.
- [x] Core: List (99788: a list kept as a global) and Get and Set Clipboard (99789, 99790). The clipboard
  is the system's, asked by the core (Win32 on Windows; wl-clipboard, xclip or xsel on Linux), not the
  window's: the window is closed while Streamerz is hidden, and a chat command still has to reach it.
- [x] YouTube: Go Live (testing, live); End Stream was already in.
- [x] YouTube: Add to Playlist (99666, by the playlist's id or link) and Get Poll Results (99665, the
  poll on the live now, read from the chat).
- [x] Spotify and song requests: Open or Close Song Requests (99834, the template's new Requests open
  setting and `msgClosed` reply), Take Back a Viewer's Requests (99835), Block a Viewer or Artist
  (99836), Change a Song Request Rule (99837) and Fade Volume (99845). Moving a request up the queue is
  out: Spotify's Web API can't reorder its queue.
- [x] OBS: Output by name (99766; the names OBS lists are offered), Lock Source (99767), Set Audio Sync
  Offset (99768) and Set Audio Balance (99769). Live test with OBS still to do.
- Streamlabs and StreamElements: points, custom alerts, skip alert, giveaway. Left out until there's
  a live account to test against.
- [x] Sounds and text to speech: native sound playback (1, 7, 30001, 30002) and a local voice.
- [x] Quality of life: chat mode for a while, then back (99544); one step to update the stream
  everywhere (Update Stream, 99734: title, category and tags on each platform picked).
- Not planned until asked: Ask AI (needs a key and a provider chosen), media control and system audio
  (per desktop), screen capture, TikTok moderation (needs a live test).

Where it met the moderation workspace (decided 2026-11-21, on merging both into 1.10.0): where
Streamer.bot has the sub-action, its code is kept and the Streamerz copy is gone. Twitch's Delete
Message (581), Resolve AutoMod Message (582), blocked terms (583, 584), unban requests (586, 587), Unique
Chat (588), Chat Delay (589), Get Chat Settings (590), Update AutoMod Settings (592, now with an overall
level), Check AutoMod Status (593), Get Moderators and VIPs (595, 596); Kick's Delete Message (35044);
YouTube's Unban User, Delete Message, Add and Remove Moderator (4015 to 4018). They took the copies'
forms (Who, Which message, a term by its text), the permission check and paging. Every Platform's Delete
Message, Timeout, Ban and Unban are Core / Moderation's (99700 to 99706); Remove Timeout stays.

## Version 1.10.0: Overlay editor, sounds and voices

The design, with the costs, codes and open questions, is in [docs/STUDIO_PLAN.md](docs/STUDIO_PLAN.md).
Nothing loads until it is used: no thread, device, browser or download for someone who never uses it.

- [ ] Check the editor at both widths. Start with Transparent and Fit, keep Test and its destination
  beside the preview, and confirm live editing. Check OBS snapshot and page reload separately.
- [ ] Verify group menus, saved folds, column dragging and hidden columns on Commands, Timers,
  Rewards and Overlays, and saved folds in Actions.
- [x] 1. The overlay page: the Overlays list opens an overlay's own page (Back to the list), with the
  preview beside the tabs (Settings, Test, Media, Live, Alerts, Code) wide and above them narrow; a core
  view (`overlay:<group>`) for MCP.
- [x] 2. Live preview: a headless Chromium streaming frames only on repaint (`Page.startScreencast`) while
  the preview is on screen, clicks and keys passed on, backgrounds (see-through, dark, light, a picture,
  the OBS scene once), Open preview in browser; closed when hidden. Done: `src/overlay_preview.rs` (the
  browser's first tab, at most 30 pictures a second, each acknowledged; JPEG, PNG when see-through),
  `StreamerzPreview`, clicks and the wheel, Fit and 100%, see-through, dark, light and OBS snapshot (one
  OBS picture when asked), closed on Back, another overlay and the window's close. A picture of the
  user's choice behind it is left out (OBS snapshot covers the need); the preview's sound is untested.
- [x] 3. Drafts: every settings change goes to preview pages at once (reloading pages that don't use
  `onSettings`), Save sends it to OBS, Revert drops it, leaving asks; Show on OBS while I edit. Done in
  the core: `?preview=1` pages, the `Draft` feed, `streamerz.preview`, the request op `draft` and MCP
  `overlay_draft`, checked in a browser. In the editor: each change of the form (`Edited`) is a draft
  the preview shows at once, the form shows the draft again after a new window, Revert and Save while
  there is one, Show on OBS while I edit (each change kept at once), and Back, Escape and the mouse's
  back button ask Save, Discard or Cancel.
- [x] 4. Test tab: any event or trigger with an editable, made-up form; bursts; this overlay, every
  overlay or as a real event (`isTest`); saved sequences in `template.test`; replay of real events;
  topics, countdowns and songs; what the page logged. Done (`core/overlay_test.rs`): the event chips as
  a list, Any trigger by its code, `name=value` lines over made-up values, a burst as one task, the
  three destinations (a real event asks first when its actions send chat or change OBS, and gives no
  credits), the ready-made sets (One of each, Gift bomb of 20, Raid of 500, TikTok rose combo, Chat
  flood), a song playing or paused, any topic, the last 50 real events to replay, and what the pages
  logged. Left for later: the overlay's own saved sequences and countdown buttons.
- [x] 5. Media tab and `controls/media.rs`: thumbnails, GIFs, video pictures, sounds with Play and a
  waveform, fonts, Used by, Add by Browse or drop, Rename that follows, Replace, Delete that warns.
  Done (`core/overlay_media.rs`, rows of the overlay page): each file's kind, size and what uses it
  (settings, list rows and pages), a picture of pictures and GIFs, Play and Stop for sounds through
  the player, Copy URL, Add by Browse, Rename that the settings follow, Replace, Delete that names what
  uses it, notices for files over 25 MB and videos OBS can't play. Left for later: the waveform, a
  picture of videos, font samples, the grid view, dropping files on the window and Play on a device.
- [x] 6. Setting kinds: `date`, `time`, `datetime`, duration `presets`, `range`, `percent`, `position`,
  `size`, `animation`, `easing`, `gradient`, `textStyle`, `sound`, `event`, `reward`, `gift`,
  `usergroup`, `scene`, `source`, `code`, `json`, `button`, `hidden`, previews on `file`; Extra CSS;
  `streamerz.place`, `animate`, `css`. Done: the kinds in `groups/kinds.rs` (checked, typed, shown),
  their fields in `core/setting_fields.rs` and the form's new controls (presets under a box, fields of
  parts, the 3 by 3 place grid, two-handle range, % sliders, a gradient bar, Keep ratio, code boxes,
  icons on check boxes in columns, buttons that press). A moment typed from now (`+15m`) goes back in
  its box as the day and time it became. Extra CSS for every overlay, live in previews and in OBS;
  `streamerz.place` (pinned to the sides, as wide as its content), `animate` (with Play from the form)
  and `css`; a `sound` reaches a page as an address and a volume from 0 to 1. The Countdown to example
  uses most of them; 351 browser checks. Changed from the plan: a position is the grid and two boxes,
  not a dot dragged on a small canvas; a gradient made in the form has two colors (more stay as CSS
  typed by hand). A `file` setting shows the picture picked under its list, and Play for a sound.
- [x] 7. Live controls: `meta.template.controls`, `streamerz.control`, the Live tab, a controls dock page,
  Set Overlay Control (99881) and Overlay Control Changed (99881), MCP `overlay_control`. Done: the
  seven kinds, checked and kept apart from the settings (`overlay_controls` in the settings file, so
  an export never carries them); the Live tab sets each one as it changes; the dock at
  `/overlays/<overlay>/-/controls`, with its address and the OBS steps on the Live tab; the page call
  and WebSocket op `control`; the trigger's `from` (window, dock, action, page, mcp); an action that
  trigger ran doesn't fire it again; the Live tab follows a value set elsewhere while it is open. The
  Countdown to example has Show, Size and Add a minute; a scenario, a core test and browser checks of
  the page and the dock.
- [x] 8. Sound player in the core: opened on the first sound, closed after the last, mixing, fades, named
  sounds (done: `src/sound.rs`, Symphonia with PulseAudio by dlopen and WASAPI, no audio crate); the
  monitor device and the device list on Linux come with the Sounds page. Done: the Output settings
  (`sounds` in the settings file: Default, monitor, master volume, sounds at once), `Monitor` as a
  device for previews, the outputs listed through `pactl` (PipeWire answers it) only when a list is
  wanted, by their descriptions.
- [x] 9. Sound sub-actions: Streamer.bot's 1, 7, 30001, 30002 and Streamerz's 99300 to 99306 (volume,
  pause, resume, master volume, info, play in an overlay, device); triggers 99300 to 99302. Done: 1, 7,
  30001, 30002, 99300 to 99304, triggers 99300 and 99301, `StreamerzSound` and the MCP tools `sounds`,
  `sound_play`, `sound_stop`; Play Sound In Overlay (99305: the page plays it, the stops reach it), Set
  Sound Device (99306, kept in Output; Set Master Volume is kept too), and Sound Device Changed (99302)
  from `pactl subscribe` on Linux and the endpoint notifications on Windows, listened to only while an
  action that is on has the trigger (checked live with a null sink added and removed).
- [x] 10. Sounds page: Playing, Library, Board (and its dock), Voices, Output. Done (`core/sounds.rs`): one
  page with Show; Playing refreshes as sounds start and end, only while the page shows; the Library
  from the actions, the overlays and the `sounds` folder, with Used by, New action with this sound and
  Add to Board; the Board's pads (sound, volume, output), its dock at `/sounds/board` signed with a key;
  Output with a test sound for each device; MCP through `core_view`/`core_action` `sounds`. A pad's key
  is an action's hotkey trigger (New action with this sound), not a key of its own.
- [x] 11. System voices: Windows speech synthesis and Linux `espeak-ng`, through the player. Done
  (`src/voice.rs`): espeak-ng started for each speech (the text on stdin, never read as an option; the
  install command for the system when it is missing), the Windows voices through WinRT; the WAV's
  sizes put right (espeak-ng streams it as endless); the Voices of the Sounds page with Say, Make
  default and the default speed, pitch and volume (`voices` in the settings file). Checked with the
  real espeak-ng 1.52 (141 voices, Portuguese of Brazil spoken through the player), run from its
  unpacked package, not installed; `docs/VOICES.md`.
- [x] 12. Neural voices: `streamerz-voice` (sherpa-onnx) built by CI with its hash in Streamerz,
  downloaded on request; the catalog with sizes, samples and licenses; downloads that resume and check.
  Done: `voice/` (`Streamerz-Voice`, sherpa-onnx 1.13.8 statically linked, GPL-3.0-or-later because it
  bundles espeak-ng while Streamerz stays MIT over stdin/stdout), `assets/voices.json` (24 Piper int8
  voices across 13 languages, Kokoro 54-voice pack, Pocket TTS pack, verified SHA-256s, sizes, RAM
  estimates, licenses and non-commercial warnings, sample URLs), resumable Range downloads with progress
  and cancellation (`src/http.rs`), `src/voice/neural.rs` (lazy start, unload, keepLoaded, Play sample),
  Sounds > Find voices, and `build.yml`/`lint.yml` publishing `Streamerz-Voice` standalone with its
  SHA-256 embedded in Streamerz.
- [x] 13. Speaking: queue and filters, a voice per viewer, Speak sub-actions 99320 to 99327, triggers
  99320 and 99321, `streamerz.speak`, the Read chat aloud template. Done (`engine/speech.rs`): a queue
  for each output and each overlay, run only while it has speeches; the filters as Speak's fields (a
  switch or a number may be a variable, as the template's `%group.x%`); `ttsVoice` per viewer; pause,
  off, stop and clear; a speech an action these triggers ran fires neither; `streamerz.speak` behind
  `voice.speak`, served two minutes at `/overlays/-/speech/<id>`; the request `StreamerzSpeech` and the
  MCP tool `speak`; the queue's controls on the Voices; a scenario with an offline voice, and the real
  espeak-ng speaking two sentences in turn.
- [x] 14. Make a voice: Mix voices (Kokoro), From a recording (Pocket TTS, with consent, verified
  first), effects. Done: Kokoro weighted style-vector mixing (2 to 4 voices placed into slot 0 of a
  same-sized `voices-mixed.bin`), Pocket TTS local cloning from WAV/MP3/OGG/M4A/FLAC decoded via
  Symphonia (or Linux mic recording via `parec`) with mandatory consent check, pure-Rust WAV pitch shift
  and audio effects (`echo`, `radio`, `robot`) in `src/voice/effects.rs`, and forms on Sounds > Voices.
- [x] 15. Alert box: the runtime page, the queue with merges and controls, rules with conditions, media,
  sound, voice, layout, animations and code, the Alerts tab editor, Play this rule. Done: the example
  Alert box (rules as a `list` setting, weights, the queue, gift bomb and TikTok combo merges, a control
  topic, place, layout, animations, sound, Extra CSS and Card HTML), 44 browser checks with drafts; the
  Alerts tab (`core/overlay_alerts.rs`: rows with pictures, a form made from the rules' columns with
  the overlay's pictures, sounds and the voices to pick, Move up, Delete, Add, all as a draft), Play this
  rule (an event made up to match its kind, platform and amount), Say aloud and Voice on each rule
  (spoken after the sound through `streamerz.speak`; the alert stays while it speaks; checked in a
  browser with the real espeak-ng). Rows saved before a column was added keep their values (the new cell
  takes its default: they were dropped before). The overlay page's rows got a right-click menu with
  their buttons, and lesser buttons as icons named on hover.
- [x] 16. Examples: Alert box, Countdown to, Sound board dock, Read chat aloud, Scene banner; the current
  ones updated. Done: Countdown to (the newer kinds and live controls), Scene banner (a title for each
  OBS scene), Sound board (a dock and a player page, so OBS mixes the sounds on their own source), Read
  chat aloud (the chat spoken in the browser source, with Reading and Skip as live controls), and the
  Alert box updated (Say aloud, Voice, the Alerts tab); every example gets Extra CSS by itself. 383
  browser checks, the speeches with the real espeak-ng.
- [x] 17. MCP and WebSocket for all of it, each with a test; docs (`OVERLAYS.md`, `SOUNDS.md`,
  `VOICES.md`, `UI.md`, references, `MCP.md`, `TESTING.md`). Done: `StreamerzVoice` WebSocket request
  and MCP tools `voices`, `voice_install`, `voice_remove` and `voice_mix`, tested by dispatch and unit
  tests; `VOICES.md`, `MCP.md`, `TESTING.md` and `README.md` updated.
- [ ] 18. Close: unit tests, scenarios, the smoke in English and pt_BR, real sounds and voices on Windows
  and Linux, the alert box in OBS, hidden RSS and idle CPU before and after (and after a voice is
  unloaded), Windows check. Linux checks, en_US and pt_BR smoke, live Piper/Kokoro/Pocket/unload checks
  and Windows type-check are done; native Windows runtime, connected Twitch + OBS RSS/CPU comparison and
  OBS live alert box check remain before closing the version.

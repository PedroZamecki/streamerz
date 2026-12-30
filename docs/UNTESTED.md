# What isn't tested yet

Everything here is built, but nobody has checked it on the real thing. If you have the setup, you can
help: try it and open an issue saying what happened (it works, or what went wrong, with the log from
`logs/latest.log`). Run Streamerz with `STREAMERZ_DEV=1` to test without sending anything to your chats.

How the rest is tested is in [TESTING.md](TESTING.md).

## On a real Windows machine

The Windows build is tested under Wine on Linux (unit tests, scenarios, the UI and the Windows paths:
see TESTING.md). 1.16.0 and 1.17.0 also ran on a Windows 11 laptop at 125% scaling: the unit tests, the scenarios, the
interface check, what the window costs, and coming back after a crash. Nobody has checked these there yet:

- **Spotify local** (Now Playing from the Spotify app): Windows' media session. Wine doesn't have it.
- **Toast Notification**: whether the toast shows, looks right, and a click on it fires Toast Clicked.
- **File Watcher on subfolders**: a change in a subfolder that already existed when the watcher started.
  Under Wine only subfolders made later are watched.
- **Mouse Click while another program has focus** (a game, OBS), and hotkeys over a real game, above all one that runs as
  administrator. Hotkeys were pressed over another program's window (`dev/windows-shortcuts.py`), not over a game.
- **Start with Windows**: that Streamerz really starts at login. The registry value is tested.
- **Saving on logout or shutdown**: that nothing is lost when Windows ends the session.
- **Saved logins** (DPAPI): that they survive a restart, and that another Windows user can't read them.
- **Opening the browser** to log in (Twitch, Kick, YouTube, Spotify), and opening folders.
- **TikTok** with the browser extension (Chrome, Edge, Brave...): its setup and sending. Reading needs no browser.
- **Sounds and voices**: playing on each output, headphones coming and going, and the system's voices.
- **Updates**: the User Account Control prompt when Streamerz is in a folder that needs it.
- **AI agents** (MCP page): finding the installed CLIs (npm's `.cmd` shims) and opening them in a terminal.
- **The tray icon** on the real taskbar, light and dark, and the window following Windows' accent colour.

## On Linux

- **Mouse Click on Wayland with real clicks**: after **Allow** in the trigger, clicks in other programs fire
  it (tested with a stand-in device and the permission flow, not with clicks from a real mouse). On
  GNOME, KDE and others: whether `mouse.x` and `mouse.y` stay 0 as expected, and that touchpads work.
- **Key Press on Hyprland with a real key press**: Streamerz binds it through Hyprland's socket and the bind
  fires the trigger (tested by dispatching the bind; keys injected by ydotool don't reach Hyprland's binds).
- **Key Press on KDE and GNOME 48+**: the desktop's prompt to allow the shortcut.
- **Key Press on a Wayland desktop without the portal** (sway, older GNOME): reading the keyboards once
  allowed.
- **Allow without a polkit agent**: the fallback that opens a terminal with sudo.
- **Updates of an installed package**: the polkit prompt, and the fallback with sudo.
- **Saved logins with a locked or missing keyring** (Secret Service) on a real desktop.
- **Desktop colours on KDE Plasma** (tested on Omarchy and with a pretend portal).

## With hardware

- **MIDI devices**, on Windows and Linux: a real controller sending (MIDI Message) and a real synth or
  device receiving (MIDI Out sub-actions). Tested with a software loopback only.
- **Elgato Stream Deck**: the real Stream Deck app with Streamer.bot's plugin (`bot.streamer.streamdeck`)
  connected to Streamerz on port 8059 (Stream Deck Connected, Disconnected, Action, and the Stream Deck
  sub-actions that change a button). Tested against the plugin's protocol, not the plugin itself.

## Triggers only fired by a connection or by polling

These need a live account or service to fire, and no automated test fires them yet. Tested so far by
hand at most:

- **Twitch**: Present Viewers, Raid Start, Raid Cancelled, Viewer Count Update, Broadcaster
  Authenticated, Broadcaster Chat Connected and Disconnected, Broadcaster and Bot EventSub Connected and
  Disconnected, 7TV and BetterTTV Emote Added and Removed, Upcoming Ad.
- **YouTube**: Broadcast Ended, Statistics Updated, Present Viewers, New Subscriber, Broadcast Monitoring
  Started and Ended, 7TV and BetterTTV Emote Added and Removed.
- **Kick**: Present Viewers, 7TV Emote Added and Removed, Viewer Count Update.
- **TikTok**: Connected, Disconnected, Stream Online, Stream Offline, Room Pin.
- **Streamlabs Desktop**: Connected, Disconnected.
- **TreatStream**: Authenticated, Connected, Disconnected.
- **Spotify**: Disconnected, Local Connected and Disconnected, Track Changed, Playback Started, Playback
  Paused, Login Expired.

The sub-actions **TikTok Set Stream Title**, **Pin Comment** and **Unpin Comment** need a live too.

The up-to-date list is `todo` in `tests/excluded.json` (`python3 -P dev/scenario-todo.py` prints it).

## Face filters

Every test uses a drawn head: no camera and no person. To try with a real one: how well a look follows, glasses, a beard,
different skins, a dark room, a hand over the face, two people, leaving and coming back, and each expression. **Behind you** too: loose hair, hands, a
chair, a second person, a room as dark as the clothes. On Windows, the add-on in a whole OBS.

## On a live channel

Sub-actions that change a channel (ads, raids, bans, timeouts, polls, predictions, title and game,
rewards) are tested against fakes of each platform's API, not on a live channel.

The owner's checklist, on a real live of each platform (`node dev/stream-check.mjs` compares what the Stream page
shows with the platform's own answer). Tick what works, and note what doesn't:

- [ ] **Twitch**: an ad, a marker and a clip from the Stream page; bans, timeouts and deleted messages while signed in.
- [ ] **YouTube**: a test broadcast's ingest check and health, a broadcast made from Streamerz (private), moderation as
  the owner and as a moderator of someone else's chat.
- [ ] **Kick**: live tags, and follows from each source.
- [ ] **TikTok**: the room's title, a real pause and resume, a title change, a moderator deleting a message, a pin with
  an end, the fallback when TikTok asks for a challenge, and gifts matching their triggers.

## Other services

- **Streamlabs**: signing in, and a donation that arrives.
- **Pear Desktop**: pressing Allow there, then song requests.
- **OpenCode and Gemini CLI** in Ask AI.
- **Hidden memory and idle CPU with Twitch and OBS really connected**: measured only with stand-ins.

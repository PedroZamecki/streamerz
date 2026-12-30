# Integrations

Everything Streamerz connects to besides the four chats and OBS. Each is off until you set it up.

## Streamlabs Desktop

In Streamlabs Desktop, open Settings → Remote Control, click the QR code to show the details, and copy
the token (the port is 59650 unless you changed it). In Streamerz, add a connection in the Stream Apps
tab with that token. "Default connection" is the one sub-actions use when they don't name one. Every
Streamlabs Desktop trigger and sub-action of Streamer.bot works, with the same arguments. Differences:
Set Browser Source URL and Set GDI Text work (in Streamer.bot 1.0.7 they do nothing), and in a
dual-output scene a source's horizontal and vertical copies both change unless "Display" picks one.

## Music: Spotify and Pear Desktop

In the Integrations page (Music):

- **Spotify**: connect your Spotify account to control playback, update Now Playing overlays and take
  song requests from chat (Spotify Premium is required for playback control).
- **Pear Desktop**: enable the **API Server** plugin in Pear Desktop (default address
  `127.0.0.1:26538`), click **Connect** in Streamerz and approve access in Pear Desktop. Install the
  built-in **Song requests (Pear Desktop)** template from **Templates -> Library** to take `!sr`
  requests and manage the queue from chat.

## Donations: StreamElements, Streamlabs, DonorDrive

In the Integrations page (Donations & alerts):

- **StreamElements**: sign in with OAuth2 (via Streamerz when configured, or with your own app using
  redirect URI `http://127.0.0.1:45566/callback`), or paste a legacy JWT token (StreamElements
  dashboard -> your account -> Channels -> Show secrets). Tips and merch arrive live, including the
  dashboard's Emulate buttons.
- **Streamlabs**: sign in with OAuth2 (via Streamerz when configured, or with your own app using
  redirect URI `http://127.0.0.1:45565/callback`), or paste a legacy Socket API Token (Dashboard ->
  Settings -> API Settings -> API Tokens). Donations, charity donations and merch arrive live,
  including test alerts.
- **DonorDrive** (Extra Life and other charities on DonorDrive): the site and your participant ID.
  Streamerz asks every 15 s whether your page changed (what DonorDrive asks for), so a donation
  shows up within 15 s.

Tip, Donation and Charity Donation triggers can filter by minimum and maximum amount.

### Connect alerts in 1.15.0

Both public sign-ins are off. Open **Integrations**, choose **Donations & alerts**, then **Set up**.
Leave **Legacy token (local)** selected and paste the token only into its masked field. Choose
**Save and connect**. Select the right channel in StreamElements before copying its JWT. For
Kick follows, the Kick account linked in Streamlabs must match the watched channel.

Streamlabs and StreamElements reconnect automatically after a temporary failure. The first
retry is after two seconds. Delays double up to one minute. A socket that never finishes
sign-in times out after 15 seconds. A refused local token needs attention. Check the selected
channel and replace a revoked token in Settings. Disconnect stops retries and keeps the token.
Use **Forget credentials** to remove the saved sign-in from the app.

For a private OAuth test, choose **Your own app (local)** and register the exact callback
shown in the form. Enter the client ID and secret locally. The Streamlabs app requests
only `socket.token`. Before approval the app owner must whitelist the testing account.
StreamElements needs a registered client for OAuth. A personal JWT works without one.

- [Streamlabs application registration](https://dev.streamlabs.com/docs/register-your-application)
- [Streamlabs API scopes](https://dev.streamlabs.com/docs/scopes)
- [StreamElements personal access](https://github.com/StreamElements/api-docs/blob/main/docs/Personal%20Access.md)
- [StreamElements OAuth](https://github.com/StreamElements/api-docs/blob/main/docs/OAuth2.md)

### Test alerts, activity and loyalty

- **Send Test Alert** runs a sample Streamlabs donation or StreamElements tip through the same code as a real
  one, then the real triggers and amount filters, then your actions. It reports each stage and says "Local
  test passed" only when every matching action finished. Test events are marked and never counted as tips.
  It proves the local pipeline, not that the provider's socket delivers: use the provider's own test button
  for that (it may run actions too). No payment is made.
- **Recent Activity** (Streamlabs) lists the newest 20 events of this session for the connected account.
  **Loyalty Lookup** (StreamElements) reads one viewer's points and rank for the verified channel. Neither
  writes anything.
- StreamElements store redemptions fire the **Redemption** trigger (1206).
- The same operations are in MCP as `core_action` (domain `integrations`): `streamlabs.test_alert`,
  `streamlabs.test_result`, `streamlabs.recent_activity`, `streamelements.loyalty_lookup`.

### Kick events through your own server

In Accounts > Kick, choose **Custom VPS relay** as the follows source to receive signed Kick webhooks from a
server you run (see `streamerz-web/vps-relay`). Enter its HTTPS address and the shared secret, pick the event
groups you want (Follows, Live status, Subscriptions and gifts, Bans, KICKs, Chat) and use **Test Relay &
Subscriptions**. The secret is sealed in the credential store and is never logged, exported or shown by MCP.
Streamerz connects to `/api/v1/desktop/kick/events/<broadcaster id>?events=...` (an older follows-only server
answers on `/follows/<id>`), checks Kick's RSA-SHA256 signature of every delivery itself and reads the event
type from the signed body, so the server can't invent or change an event. Chat events pass through your
server. `kick_follows` in MCP has `test_relay` and `forget_relay_secret`.

## Webhooks and remote integrations

- **Discord Webhook**: post basic messages, embeds, custom username/avatar and TTS directly to Discord webhooks.
- **IFTTT**: send basic and advanced notification triggers directly to IFTTT webhooks.
- **Pronouns**: fetch and cache user pronouns using the alejo.io Twitch Chat Pronouns API, populating standard pronoun variables.
- **Remote Instances**: connect multiple Streamerz or Streamer.bot instances via WebSocket clients or servers, sending and waiting for remote triggers and signals.

## Hotkeys, inputs, MIDI and voice control

- **Inputs & Hotkeys**: On Windows, the Keyboard Press sub-action sends a key and optional modifiers.
  Keyboard simulation is not implemented on Linux. Key Press and Mouse Click triggers, stored as Streamer.bot stores them (SharpHook's `keyCode` and `modifierMask`).
  In **Key Press** or **Keyboard Press**, click the keyboard button and press your combination. Esc cancels.
  Use the list for Esc, F13 to F24 or a combination the desktop keeps. Choose the modifiers and search for
  the key. The eraser turns off a saved shortcut. Save the form to apply changes.
  While recording, Streamerz releases its own shortcuts. Another program or the desktop can still take a
  key, even if you pick it by hand. AltGr has no separate modifier in this format. Windows tells
  both Enter keys apart, and the keypad's keys work whatever Num Lock says. Keys are named by what your keyboard's layout prints on them, and the list
  has only the ones it can type without Shift. On Windows a punctuation code is a key's place, as in Streamer.bot, so
  47 is **/** on a US keyboard and **;** on a Brazilian one. On Linux it is the sign itself. Signs Streamer.bot has no
  code for (**ç**, accents, other alphabets) have codes of Streamerz's own, which Streamer.bot doesn't know. With several
  layouts on Wayland, the first one that has the sign counts.
  Triggers work whichever program has focus and listen only while an enabled action uses them:
  - Linux on X11: the X server gives both (key grabs and XInput2's clicks). Nothing to set up.
  - Linux on Wayland, keys: the desktop's Global Shortcuts portal (xdg-desktop-portal), with no root and no
    `input` group. KDE and GNOME ask you to allow each shortcut. On Hyprland, Streamerz binds them itself
    through Hyprland's socket while it runs (non-consuming, so other programs still get the keys) and
    removes them when it quits. The portal needs an app id, so a hidden `streamerz.desktop` is written to
    `~/.local/share/applications` the first time. A desktop without the portal (sway, older GNOME) can
    read the keyboards instead, once you allow it in the trigger.
  - Linux on Wayland, clicks: Wayland gives no program the clicks made in other windows, so Streamerz reads
    the mice themselves. The Mouse Click trigger has an **Allow** button: it asks for your password once
    (polkit, or sudo in a terminal) and adds `/etc/udev/rules.d/70-streamerz-mice.rules`, which lets the
    person at the computer read mice and touchpads (systemd's `uaccess`, as for sound cards). Keyboards
    stay closed. **Remove access** deletes the rule. Only button presses are read. The pointer's place
    comes from Hyprland; other Wayland desktops don't share it (`mouse.x` and `mouse.y` are 0), and a
    touchpad's taps aren't clicks the device sees.
  - Windows: Windows' own shortcuts (RegisterHotKey), and the keyboard itself (raw input), so a combination another
    program already holds still works, in both. Nothing is read while no action uses a key. A mouse hook only while a Mouse Click trigger is used.
  - Mouse Click's **Button** is one of the five, or **Any button**. `mouse.button` is 1 left, 2 right, 3 middle, 4 back, 5 forward.
- **MIDI**: the MIDI Message trigger reads every input while an enabled action uses it, and the MIDI Out sub-actions send
  to the device they name. Linux uses the system's raw MIDI devices, Windows uses winmm.
- **Voice Control**: retired in 1.6.0.

## Decks and Stream Deck

- **Streamer.bot Decks**: not supported, as they need Streamer.bot's website. Their sub-actions are kept on import and
  skipped with a log line.
- **Elgato Stream Deck**: once turned on in Servers, Streamer.bot's Stream Deck plugin connects on port 8059. Its key
  presses and connection start triggers. Not tested with a real Stream Deck yet.

## File I/O, file tail, watcher and process triggers

- **File Operations**: Write to File (append or overwrite), Read Lines, Read Specific Line, and Read Random Line sub-actions with variable expansion and auto-typing.
- **File and Folder Checks**: File Exists and Folder Exists sub-actions for testing path presence and setting boolean arguments.
- **File Tail, File Watcher and Process Triggers**: The engine can dispatch these events, but no monitoring source is connected yet.


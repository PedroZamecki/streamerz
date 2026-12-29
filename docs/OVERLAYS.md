# Overlays

An overlay is one or more `.html` pages, with the files they need beside them (pictures, sounds, fonts) and settings anyone can change without touching the HTML. Streamerz serves it on the HTTP server's port and sends it live data. Nothing is hard coded: you write the pages (or start from an example), and they travel in one `.streamerz` file when you share them.

An overlay needs no actions. When it does (a poll started by `!poll`, a wheel that spins on `!spin`, a dock of buttons), a group of actions of the same name is **connected** to it: see "Overlays and actions".

## Make one

1. Turn the HTTP server on (Servers). The default port is 7474.
2. Open **Overlays** and press **New overlay**. It makes an overlay with a starting page, `index.html`,
   one setting, and `streamerz.d.ts` (the types of `window.streamerz`, for an editor to offer names as
   you type). **Open folder** shows the files: edit them with any editor, and the open page loads again
   when you save.
3. Select the page and press **Add to OBS** and pick the destination scene, or
   **Copy URL** and paste it in a browser source yourself:
   `http://127.0.0.1:7474/overlays/<overlay>/<file>`
4. `http://127.0.0.1:7474/overlays` lists every overlay.

The address Add to OBS gives carries a mark (`?streamerz=...`) made from this install's own key: the
Stream page knows the source as one of your overlays wherever it is served from (another computer, a
changed port, `localhost`), and a page saved to disk with **Save as page** by the token inside it. An
address without the mark still counts on this computer, for an overlay you have. A known overlay layer
gets **Settings**, **Controls** (its live controls), **Test** and **Edit** on the Stream page.

**My look** holds your name, socials, two colours and fonts, once. Every overlay whose settings follow it
changes with it, until you change that setting in the overlay itself; **Also where I changed them** makes them all
follow again. See "Style".

**Generate overlay** makes one in three steps: a style, a kind, then the details. The six styles are made of
different things, not only of different colours: **Poster** (flat ink, heavy type), **Comic** (thick outlines,
printed dots), **Arcade** (pixels), **Scrapbook** (torn paper, tape, handwriting), **Film** (a title card over
the picture) and **Art deco** (gold lines, a cinema of the thirties). Each brings its fonts and colours.
**Full page** is the whole canvas (16:9 or 9:16) in one style, as one browser source: pick its widgets
(camera frame, chat, alerts, goal, now playing, poll). Each sits in its own box: its settings have
Left, Top, Width and Height (canvas pixels) next to its own options, and a live control with its name
turns it on or off. Both are one click away on the Stream page, so a widget is moved or
hidden without leaving it.

**Page and permissions** sets a page's name, the size Add to OBS gives it, whether it is made for a dock,
and what the overlay's pages may ask Streamerz to do. For a dock page **Add to OBS** shows the steps in
OBS (Docks, Custom browser docks) with the address already copied.

**Test** sends made-up data to the open pages of the selected overlay, and to nothing else: no chat, no
action and no other overlay sees it. Each press sends the next ones: a chat message from another
platform, another kind of event (a sub, a Super Chat, a gift, a raid, a follow, a cheer), a TikTok gift
whose combo grows, and a song with a cover. They are built as the real ones are, so a page that works
with Test works live. A template adds its own in `template.test` (see "Share an overlay").

## Overlays and actions

An overlay and a group of actions are two things. The Overlays page lists overlays; the Actions page
lists groups of actions. When one of each has the same name they are **connected**: the overlay's pages
can run the group's actions (`streamerz.run`, with the permission `actions.run`), the actions read the
overlay's settings as `%group.name%`, and they are shared together in one file.

- On the Overlays page the column **Connected actions** shows a chain and what the group holds.
  **Connect to actions** gives the overlay a new, empty group of its name, or takes a group you already
  have (its actions, commands, timers and settings move under the overlay's name, so the page's address
  stays the same). **Disconnect** takes the group out of Actions: its actions stay there without a group,
  and the overlay keeps its pages and settings.
- On the Actions page a connected group has a chain at its right. Deleting it says that an overlay is
  connected, and only the group goes: the overlay stays on the Overlays page.
- Deleting an overlay's last page deletes the overlay; actions connected to it are never deleted.

Of the examples, Subathon, Top gifters, Poll, Prize wheel and Buttons dock come with actions; the others are overlays alone.

## Work on a page

OBS and the editor show the first drawing together with its settings, fonts, pictures and chat history.
If your page draws after an asynchronous read, call `streamerz.waitFor(draw())` as it starts, where
`draw` returns a promise. The page stays transparent until it is ready, for at most four seconds.
`await streamerz.ready` waits for that moment. A page with no listeners still opens no connection.

**Open folder** shows the overlay's files. Edit them with any editor: when a file is saved, the open
pages of that overlay load again by themselves, in OBS and in a browser, so there is nothing to refresh.
The folder is watched by the system only while one of its pages is open.

A mistake in the page's script shows in **Log** as `Overlay <name>: <what went wrong> (line N)`, with
the line of your file (OBS has no console to look at). `streamerz.log(text)` writes a line there too.

**Inspect** shows what the overlay is doing now: its open pages and what each listens to, what they
logged and their errors, and the last messages sent to them. It is the first place to look when a
page shows nothing.

A file you put in the folder yourself (a picture, a sound, a second page) is the overlay's at once: it
is served, and it is in the list of files (and in what you share) from the next save or **Refresh**.

**Guide** (the book, above the list) opens this guide from Streamerz itself, at
`/overlays/-/guide`, so it is the one for the version you run.

## Examples

**Examples** (top of the Overlays page) lists overlays that come with Streamerz. **Add** puts one
here (with its actions, for the ones that have them); from there it is yours: change its settings, or press **Open folder** and edit its
page. Each one is short and commented, made to be read:

| Example | Shows | Uses |
|---|---|---|
| Clock | The time of day | settings only, the simplest one |
| Subathon | A countdown that grows with Twitch subs, community gifts and matching donations, even with its page closed | countdown actions, `streamerz.countdown`, duration, color and font settings |
| Viewer counter | The viewers of each platform and their total, counting up and down | the topic `viewers`, a `platforms` setting |
| Ad break | A badge with the time left while Twitch plays an ad | the topic `ad`, counting from an end time |
| Now playing | The song of the Spotify app on this computer: cover, title, artist, a bar that follows it. Three layouts, the accent taken from the cover | `streamerz.song`, `streamerz.position` (needs no Spotify login) |
| Chat overlay | The chat of every platform as the Chat page draws it: badges, emotes of every provider, replies, events | `streamerz.chat`, `streamerz.alerts`, `streamerz.line` |
| Flying chat | Messages fly across the screen, right to left (danmaku) | `streamerz.chat`, `streamerz.line` |
| Emote wall | Chat emotes float up the screen, capped per message and on screen; moderation removes them | `streamerz.chat`, resolved emote pictures, CSS transforms |
| Top gifters | Twitch gifted subscriptions, counted by actions with the page closed; change Period to start fresh | persistent group values, `streamerz.onSettings`, no page writes |
| Credits roll | Selected names from the stream scroll once or repeat | one HTTP read of `/GetCredits`, a `list` of sections, a browser animation |
| Song request queue | Upcoming requests from the Song requests (Spotify) action template, or another template | `streamerz.on`, the topic `songrequests.queue` or your own published array |
| Alerts | A card for each follow, sub, gift, cheer, Super Chat, raid and reward, in its platform's color, with who did it | `streamerz.alerts`, `streamerz.avatar`, `streamerz.logo` |
| Alert box | Every alert of every platform as you set it up: rules with conditions (bits, viewers, months, coins), a picture, GIF or video, a sound and a text each, in a queue, at the place and with the animations you pick; pause, skip and replay from an action | `streamerz.alerts` with `kind` and `args`, a `list` of rules, sounds and pictures of the overlay, a control topic, your own CSS and HTML |
| TikTok gifts | Each gift on your TikTok Live, with a count that grows through a combo | `streamerz.event("TikTok.Gift")` |
| Poll | One poll for every platform: `!poll Question \| One \| Two`, viewers vote by typing a number. Comes with its commands, actions and a dock to run it from | topics set by an action, `streamerz.chat`, `streamerz.say`, a second page |
| Prize wheel | A wheel with your own slices, each with its chances. `!spin` turns it and the result goes to the chat | a topic set by an action, a `list` setting |
| Chat dock | The chat with a box to write in, for an OBS dock | `streamerz.chat`, `streamerz.say`, a dock page |
| Goal bar | A bar that fills with follows, subs, cheers or TikTok coins, and keeps its count across restarts | `streamerz.alerts` with `kind` and `args`, `streamerz.set`, `streamerz.testing` |
| Starting soon | A full screen with your picture, a countdown and music | `file` settings (a picture and a sound) |
| Buttons dock | A dock with a button for each action connected to it, and a banner the buttons show | `streamerz.actions`, `streamerz.run`, an `action` setting, two pages |
| Scene banner | A title for each OBS scene, shown as the scene changes | the event `Obs.SceneChanged`, a `list` of scenes, `textStyle`, `gradient`, `position` and two `animation` settings |
| Sound board | A dock of buttons playing the overlay's sounds through a browser source, so OBS mixes them on their own | a dock page, a topic, a second page that only plays sounds |
| Read chat aloud | The chat spoken in the browser source, one message after another, with a caption of who is read | `streamerz.chat`, `streamerz.speak` (`voice.speak`), live controls Reading and Skip |
| Studio layers | Chat, event alerts and a camera frame as separate OBS sources, or one full layout | A shared Style setting, per-source URL options, clear chat and skip alert controls |
| Countdown to | Counts down to a day and time, then says so with a sound; Try the end shows it now | `datetime`, `textStyle`, `position`, `animation`, `gradient`, `percent`, `sound` and `button` settings, `streamerz.css`, `streamerz.place`, `streamerz.animate` |
| Doodles | Drawn by hand with a marker: a cat that waves, holds a mug and hugs a heart, windows, stickers, bubble letters | Six scenes in both orientations, chat, sound alerts and saved supporter names; follows My look |
| Naturalist | Cut-out engravings of flowers, birds and butterflies that flap; the waiting screen is a postcard whose postmark counts down | the same |
| Arcana | A tarot table: cards of 1909 that turn over for each alert, a sky wheel, a candle that burns down with the countdown, a raven | the same |
| Tiny Town | A pixel village: your viewers walk in it when they chat, a raid marches in, day, dusk or night | the same, and a page of the villagers alone |
| Front Page | A newspaper printed while you stream: the camera is its photo, chat writes letters to the editor, an alert is an extra edition that spins in | the same, and its own camera places and alert sounds |
| Departures | A station hall: a split-flap board announces each alert, chat is printed on tickets, a train goes through while they wait | the same |
| Porthole | Inside a submarine: a round camera, chat outside a second window, and whoever arrives is a contact on the sonar | the same |
| Curtain Call | A theatre: the camera is the whole stage, chat is the front rows, and the curtain closes in for a sign with bulbs | the same |
| Liner Notes | A listening session on vinyl. A record slips out of its printed sleeve, chat fills the liner notes and alerts arrive on tape. | the same |
| Mission Control | A flight desk with a paper flight plan, a tracking screen, toggle switches and radio calls from chat. | the same |
| Night Market | A ramen counter at dusk. Lanterns sway over the shop curtain, steam curls up from the soup and chat fills the order slips. | the same |
| Matrix | Green code rain, a terminal countdown and a camera with rotating socials | Six scenes in both orientations, chat, sound alerts and saved supporter names |
| Afterglow | Shooting stars over a neon sunset, a striped sun and electric blue frames | Six scenes in both orientations, chat, sound alerts and saved supporter names |
| Meadow | A hillside cottage, drifting petals and cream paper name plates | Six scenes in both orientations, chat, sound alerts and saved supporter names |

Doodles, Naturalist, Arcana, Tiny Town, Front Page, Departures, Porthole, Liner Notes, Mission Control, Night Market and Curtain Call are **sets**: they share
`assets/examples/kit` (the countdown, names, alert queue, chat and scenes) and each brings only its drawing in
`theme.js` and `theme.css`. A set may bring its own `scenes.json` too, to put the camera somewhere else, and a
`sound(alert, {tone, noise})` that plays its alerts with a few notes in place of the kit's bell; the volume is the same
setting. The first four use pictures in the public domain or CC0, credited in each one's `CREDITS.txt`; the rest are
drawn by their own code.

Their source is in `assets/examples/<name>`: a `template.json` and a `files` folder, exactly what a
`.streamerz` file holds when unpacked. `dev/test-examples.mjs` opens each one in a browser.

**Alert box** is set up entirely in Settings. Each line of **Rules** is one alert: When (the kind of
event), From (a platform or Any), At least and At most (the bits of a cheer, the viewers of a raid,
the subs of a gift bomb, the months of a resub, the money of a Super Chat, the coins of a TikTok gift;
0 at most has no end), the Text (with `%user%`, `%amount%`, `%event%`, `%message%`, `%gift%`,
`%months%`, `%tier%`, `%coins%` and `%platform%`), a Picture and a Sound (files of the overlay, such
as `img/star.svg`, a sound that comes with Streamerz such as
`sounds/follow.wav` ([the list](SOUNDS.md#sounds-that-come-with-streamerz)), or web addresses; a video plays muted), the Volume, the
Seconds it stays and a Weight. The first rule that matches plays, or one of the matching rules by
weight. Put your files in its folder (**Open folder**) and name them in a rule. The queue shows one
alert at a time, several together, or only the newest; a gift bomb is one alert and a TikTok combo
grows on its one card (with its setting off, it shows once, when it ends). An action controls it with the **Overlay** sub-action: topic `alertbox`, value
`{"do": "pause"}` (or `resume`, `skip`, `replay`, `clear`, `mute`, `unmute`), and the box says what it
is doing in the topic `alertbox.state`. **Extra CSS** and **Card HTML** change its look without
touching its page.

Subathon starts on installation. Run **Subathon: reset** in Actions to apply a new starting time.
The maximum is applied by the next reset or addition. Its Clock ID setting connects the page and its
actions; give independent clocks different IDs. Community gifts count their quantity once, and
donations must match the configured currency.

Top gifters counts Twitch single and community gifts once per gift. Totals are keyed by viewer ID,
so two people with the same name remain separate. Actions save them even when the page is closed.
Period selects a saved board; increase it for a fresh board, or return to an earlier number. Test
previews made-up totals on the page without storing them.

Song request queue is a display. Add **Song requests (Spotify)** in Actions and set up Spotify to
accept requests. The built-in topic `songrequests.queue` is an array of `{title, artist, user, uri}`.
Request actions, removals, clearing and the existing local media watcher update it. The current song
and requests taken back are omitted. A page opening late receives the current snapshot. Spotify API
reads occur only with Spotify enabled, pending requests and a queue listener, on a media track change;
there is no queue polling timer. If the local Spotify app is unavailable, the next request command
refreshes the known queue. Another template can use `streamerz.publish("my.queue", rows)` and set
the display's Topic to `my.queue`.

Credits roll reads `/GetCredits` once on opening. Its section rows name fields such as
`events.follows` or `users.moderators`. Reopen the page to read fresh credits. Test supplies made-up
credits to the page without changing the stream's records.

## Share an overlay

In Overlays, select a page and press **Export**. It writes one `.streamerz` file with everything the
overlay holds: its pages and files, its settings (the defaults, unless you tick the values too), and the
connected actions, commands and timers. An overlay with no actions is shared the same way. If something is worth a
look first (no description, a link to a file that is not there, a permission a page uses but the overlay
does not ask for, text that looks like a login), it says so.

The file is a zip: `template.json` (what it is), `actions.json` and `files/`. Anyone can open it and keep
the folder in git.

A setting in `template.json` (`meta.variables`) has a `name`, a `label`, a `default` and a `kind`, and the
settings form draws each kind with its own control:

| Kind | Holds | Drawn as |
| --- | --- | --- |
| `text` | text; `accept` is `ai.agents` or `ai.models` for one of the AIs connected | a box, or the list |
| `lines` | text of several lines (a list, one item per line) | a tall box |
| `integer`, `number` | a number | a box |
| `slider` | a number from `min` to `max`, in steps of `step` | a slider, with its value |
| `boolean` | true or false | a check box |
| `choice` | one of `options` | a list |
| `color` | `#rrggbb`, or `#rrggbbaa` when see-through | a color picker: a palette, or hue, saturation, lightness and opacity |
| `font` | the name of a font, empty for the system's | a list of the fonts installed here, narrowed by typing |
| `duration` | milliseconds | a box, typed as `h:mm:ss` |
| `file` | one of the overlay's files, or a web address (empty: none); `accept` is `image`, `sound`, `video` or `font` | its files of that kind to pick, or one typed or found with Browse (a file of this computer is copied into the overlay) |
| `platforms` | a list of `twitch`, `youtube`, `kick`, `tiktok` | a check box with the logo of each |
| `action` | the id of one of the actions connected to the overlay (empty: none) | a list of those actions |
| `list` | rows: a list of objects with one value for each of its `columns` | a box with a row a line, the cells between bars: `Pizza \| 2` |
| `date` | a day, `YYYY-MM-DD` (empty: none) | a box with Today, Tomorrow and Next week under it |
| `time` | a time of day, `HH:MM` | a box, with the `presets` you give under it |
| `datetime` | a moment, in milliseconds since 1970 (0: none) | a box typed as `YYYY-MM-DD HH:MM`, `+15m` or `20:00`, with In 15 minutes, In 1 hour and Tonight at 20:00 (or your `presets`) |
| `range` | `[from, to]`, between `min` and `max` | a slider with two handles |
| `percent` | a number from 0 to 100 | a slider with % |
| `position` | `{anchor, x, y}`: one of nine places (`top-left`, `top`, `top-right`, `left`, `center`, `right`, `bottom-left`, `bottom`, `bottom-right`) and pixels from it | a 3 by 3 grid and two boxes; `streamerz.place(el, value)` puts an element there |
| `size` | `{width, height}` in pixels | two boxes and Keep ratio |
| `animation` | `{name, durationMs, delayMs, easing}`, the name one of `none`, `fade`, `slide-up`, `slide-down`, `slide-left`, `slide-right`, `zoom`, `pop`, `bounce`, `flip`, `shake` | two lists, two boxes and Play (it plays again in the pages); `streamerz.animate(el, value)` plays it |
| `easing` | a CSS easing (`ease-out`, `cubic-bezier(...)`) | a list |
| `gradient` | CSS: `linear-gradient(90deg, #7c3aed, #db2777)` | two colors, an angle and a bar showing them |
| `textStyle` | `{font, size, weight, color, outline, outlineColor, shadow}` | one group of controls; `streamerz.css(value)` gives the CSS |
| `sound` | `{file, volume}`: one of its sounds and how loud (0 to 100) | its sounds to pick or Browse, a volume and Play |
| `event` | a list of kinds of events (`follow`, `sub`, `resub`, `giftsub`, `giftbomb`, `cheer`, `raid`, `superchat`, `supersticker`, `member`, `gift`, `share`, `reward`, `powerup`, `announcement`, as `streamerz.alerts` calls them) | a check box with an icon for each |
| `reward` | `{platform, id, title}` (empty: none) | the rewards of the Twitch and Kick channels |
| `gift` | `{id, name, coins, picture}` (empty: none) | TikTok's gifts with their pictures, narrowed by typing |
| `usergroup` | the name of a user group | a list of the user groups |
| `scene`, `source` | the name of a scene or source in OBS | a list of them while OBS is connected, a box when not |
| `code` | text; `accept` is `css`, `html` or `js` | a tall box in a fixed-width font |
| `json` | any value | a box checked as JSON |
| `button` | nothing | a button: pressing it publishes the topic `<overlay>.<name>` (`streamerz.on("Clock.reset", (v, old) => ...)`) |
| `hidden` | any value | not drawn: kept and shared with the overlay |

`duration`, `time` and `datetime` take `presets`, the values one click away under the box, as they
are typed: `"presets": ["30s", "1m", "5m"]`.

Every overlay also has **Extra CSS**, under Code at the end of its settings: CSS that Streamerz puts
on its pages after their own, so a look changes without opening the files.

A `file` setting reaches a page as the address it is served at, so it goes straight into an `<img>`, an
`<audio>` or a CSS `url()`. A `list` declares its `columns`, each a setting of a simple kind (`text`,
`integer`, `number`, `slider`, `boolean`, `choice`, `color`, `duration`) whose `default` fills a cell
left out:

```json
{"name": "slices", "label": "Slices", "kind": "list",
 "columns": [{"name": "label", "label": "Slice", "kind": "text", "default": ""},
             {"name": "weight", "label": "Chances", "kind": "integer", "default": 1}],
 "default": [{"label": "100 points", "weight": 2}, {"label": "Nothing", "weight": 1}]}
```

`description` is shown when the pointer rests on the label, and `section` puts a heading above the
setting, for the ones from there on. `showIf` shows a setting only while another one (a choice or a
check box) has a value: `"showIf": {"setting": "look", "is": "Custom color"}`.

### The Alerts tab

An alert box (an overlay whose rules are a `list` setting called `rules`, as the Alert box example)
gets an **Alerts** tab on its page: a row for each rule with its picture, **Play this rule** (an event
made up to match it, on the preview), Edit, Move up and Delete, and **Add a rule**. The rule's form has
its columns: when and from where, the amounts, the text, a picture and a sound picked from the overlay's
files (or brought in with Browse), and **Say aloud** with a **Voice**: words spoken after the sound by a
voice of this computer (the page needs `voice.speak`). Changes are a draft, as on Settings: the preview
shows them at once and Save sends them to OBS.

A row added to a `list` setting after rules were saved is fine: a saved row with no cell for a new
column takes the column's default.

### Live controls

Settings are what is set before going live; **controls** are what is changed while live. An overlay
declares them in `meta.template.controls`:

```json
"controls": [
  {"name": "show", "label": "Show", "kind": "toggle", "default": true},
  {"name": "speed", "label": "Speed", "kind": "slider", "min": 1, "max": 10, "default": 5},
  {"name": "spin", "label": "Spin", "kind": "button", "icon": "rotate-cw"}
]
```

Kinds: `button`, `toggle`, `slider` (with `min`, `max`, `step`), `choice` (with `options`), `number`,
`text` and `color`. They are set from the overlay's **Live** tab, from their dock (Live shows its
address: in OBS, Docks, Custom Browser Docks), from an action (**Set Overlay Control**, 99881), from a
page (`streamerz.control.set`) or by an assistant (`overlay_control`). Each change reaches every page of
the overlay at once and fires **Overlay Control Changed** (99881) with `overlay`, `control`, `value`,
`old` and `from` (`window`, `dock`, `action`, `page`, `mcp`). Their values are kept across restarts,
apart from the settings: sharing the overlay shares the controls and their defaults, never what they
hold now. The Countdown to example has three.

`meta.template.test` is what Test adds for this overlay: `{"topics": {"name": value}, "events":
[["Chat.Line", {...}]]}`. The Poll example starts a made-up poll and votes in it that way.

To take one in, press **Import** and give the file's path or its `https` address. Before anything
changes you read what it holds, what its pages may do, and whether it is new, updates one you have
(what you set there stays) or replaces one of the same name.

An update keeps your values, and whatever you changed yourself: files, actions, commands and timers you didn't touch
take the new version, and new ones come in turned off. An older version than yours is only installed after asking.

If a new version of yours renames a setting, say so in `meta.template.migrations`, once for each older version:
`{"1.0.0": {"addedReply": "msgAdded"}}` moves what someone on 1.0.0 had in `addedReply` to `msgAdded`.

## In the page

Streamerz adds `window.streamerz` to the top of the page:

```html
<div id="n"></div>
<script>
  streamerz.on("viewers", v => n.textContent = v.total);
</script>
```

| Call | What it does |
| --- | --- |
| `streamerz.settings` | The overlay's settings (`%group.name%` in actions), so colors, texts and sizes are edited in Streamerz and not in the HTML. A `file` setting is the address to load. |
| `streamerz.on(topic, fn)` | `fn(value, old)` runs with the topic's current value, then at every change. `old` is true for the value from before the page opened: a page that acts on a change (spin the wheel) skips it. |
| `streamerz.event("Source.Type", fn)` | `fn(data)` runs for any Streamerz event, such as `Twitch.Follow`. `Twitch.*` is every event of a source. Use `streamerz.song()` for the current song. |
| `streamerz.offEvent("Source.Type", fn)` | Removes that callback. The page stops requesting the event when its last callback is removed. |
| `streamerz.onSettings(fn)` | `fn(settings)` now and whenever a setting changes in Streamerz, with no reload. |
| `streamerz.speak(text, {voice, speed, pitch})` | Resolves with an `<audio>` of the text spoken by a voice of this computer (the default voice when none is given), for the page to play in step with what it shows. Needs `voice.speak`. |
| `streamerz.control(name, fn)` | `fn(value, old)` with a live control's value now (old is undefined) and at every change; a button calls it when pressed. `streamerz.control.set(name, value)` sets one, to keep a toggle in step with the page. |
| `streamerz.controls` | The live controls' values now, by name. |
| `streamerz.place(el, position)` | Puts an element where a `position` setting says, absolutely, as wide as its content. |
| `streamerz.animate(el, animation, {out})` | Plays an `animation` setting on an element (backwards with `out: true`, to leave); resolves when it ends. Given the setting itself (`s.enter`), Play on the form plays it again. |
| `streamerz.css(textStyle)` | A `textStyle` setting as CSS: `el.style.cssText += streamerz.css(s.title)`. |
| `streamerz.countdown(id, fn)` | A countdown's `{running, remainingMs, deadlineMs, maxMs}` now and at every change. Count from `deadlineMs` in the page: no ticks are sent. |
| `streamerz.chat(fn, {history, removed})` | Every chat message of every connected platform, the moment it arrives (also what you send from Streamerz), as the Chat page shows it: `{platform, user, userId, color, badges: [{label, url, art, icon, text, back, edge, after}], text, parts: [{t}` or `{e, u, big, w}], time, msgId, avatar, reply, broadcaster, moderator, vip, subscriber, action, gif, picture, tag}`. The name's color is already readable and the emotes of every provider (the platform's, 7TV, BetterTTV, FrankerFaceZ) are already found. `history` gives the newest ones first; `removed` gets `{platform, msgId, userId}` when a moderator deletes a message or a user's messages, and with both ids empty when they clear the platform's chat. Needs `chat.read`. |
| `streamerz.alerts(fn, {history})` | What happens in the channels, on every platform: a follow, a sub, a gift, a cheer, a Super Chat, a raid, a reward. A chat line with `{event` (what happened, in words)`, icon` (a Lucide name: `star`, `gift`, `swords`, `user-plus`, `gem`...)`, accent, cost, picture, text}`. One that happens now also has what a page counts with: `kind` (`follow`, `sub`, `resub`, `giftsub`, `giftbomb`, `cheer`, `raid`, `superchat`, `supersticker`, `member`, `gift`, `share`, `reward`, `powerup`, `streak`, `announcement`, `timeout`, `ban`), `trigger` (the trigger's name) and `args` (its arguments: `bits`, `viewers`, `gifts`, `coins`, `amount`...). A TikTok combo (`giftType` 1) comes once per tick as it grows, with `repeatEnd` true only on the last: count that one. Needs `alerts.read`. |
| `streamerz.line(line, {platform, time, avatar, badges})` | A chat line or an alert as an element, drawn as the Chat page draws it, for the page's CSS to dress: `.sz-line` holding `.sz-reply`, `.sz-what` (an event), `.sz-head` (`.sz-platform`, `.sz-time`, `.sz-avatar`, `.sz-badge` (`.sz-pill` too for a label with words, like TikTok's), `.sz-name`), `.sz-text` (with `.sz-emote`) and `.sz-picture`. What a chatter typed is put in as text, never as HTML. |
| `streamerz.words(line)` | Only the message, as nodes, with its emotes as pictures. |
| `streamerz.avatar(line)` | A Promise of the picture of who wrote a line or caused an event (`""` when there is none). YouTube and TikTok send it along; Twitch and Kick are asked once per person. |
| `streamerz.song(fn)` | The song of the Spotify app on this computer, at every change (a new song, a pause, a seek): `{title, artist, album, cover, playing, durationMs, positionMs, at}`. It is the topic `song`. The player is watched only while a page listens, with no login and no timer. |
| `streamerz.position(song)` | Where the song is now, in milliseconds: count on with it, nothing is sent while a song just plays. |
| `streamerz.logo(name)`, `streamerz.icon(name, color)`, `streamerz.asset(path)` | The address of a picture Streamerz has: a platform's logo, a Lucide icon in a color, or any of them by path (see "Pictures"). |
| `streamerz.platforms` | Each platform's `{name, color}`. |
| `streamerz.run(action, args)` | Queues an action connected to the overlay, by name or id. Needs `actions.run`. |
| `streamerz.actions()` | A Promise of the actions connected to the overlay, `[{id, name, enabled}]`, for a page that offers them as buttons. Needs `actions.run`. |
| `streamerz.say(text, {platform, bot})` | Sends to chat, on every connected platform by default. Needs `chat.send`. |
| `streamerz.set(name, value)`, `streamerz.get(name)` | A value of the overlay, kept across restarts and read by actions as `%group.name%`. Writing needs `values.write`. |
| `streamerz.publish(topic, value)` | Sets a topic for every page listening with `on()`. |
| `streamerz.log(text)` | A line in Streamerz's log (OBS has no console to look at). |
| `streamerz.lang` | The language Streamerz is in (`en-US`, `pt-BR`), for a page that writes its own words. |
| `streamerz.testing` | True while the page handles what **Test** sent: a page that keeps a count (the Goal bar) shows it but does not keep it. |
| `streamerz.preview` | True on a page opened as a preview (its address ends in `?preview=1`): it shows the settings being changed before they are saved, and loads again by itself when it doesn't follow `onSettings`. OBS's pages keep the saved ones. |

The calls that ask Streamerz for something return a Promise, rejected with the reason when refused.

```html
<div id="clock"></div>
<script>
  let c;
  streamerz.countdown("the-countdown-id", state => c = state);
  setInterval(() => {
    if (!c) return;
    const ms = c.running ? Math.max(0, c.deadlineMs - Date.now()) : c.remainingMs;
    clock.textContent = new Date(ms).toISOString().slice(11, 19);
  }, 250);
</script>
```

The page connects only if it asks for something, with one WebSocket on the same port
(`/overlays/events`), and connects again by itself when Streamerz restarts. A WebSocket and not
server-sent events, because a browser keeps only six of those open to one address: with more pages
than that in OBS, the rest would wait forever. A plain `GET /overlays/events` still answers as
server-sent events, for tools.

## What a page may do

A page reads what is on screen anyway (viewers, ads, topics, its own settings) with no permission.
Everything else is listed in its `permissions` (**Page and permissions**, or MCP `overlay_save`), and a
page of another overlay, or one Streamerz did not serve, is refused:

| Permission | Lets its pages |
| --- | --- |
| `chat.read` | Read the chat of your channels |
| `alerts.read` | See follows, subscriptions, gifts, donations and raids |
| `chat.send` | Send chat messages as you |
| `actions.run` | Run the actions connected to it |
| `values.write` | Store values of its own |
| `voice.speak` | Speak text aloud with the voices of this computer (`streamerz.speak`) |

## Files

An overlay's files live in the `groups` folder beside `streamerz.json`, not inside it. A name may have
folders (`img/wheel.png`), so a page links its styles, scripts, pictures, sounds and videos with
relative addresses. Large files are sent in pieces and a video can be sought.

## Pictures

A page may use the pictures Streamerz is drawn with, at `/overlays/-/...`:

| Address | Is |
| --- | --- |
| `brands/<name>.svg` | a platform's or an app's logo: `twitch`, `youtube`, `kick`, `tiktok`, `spotify`... |
| `badges/<platform>-<role>.svg` | a chat badge the platform gives no picture for |
| `emotes/tiktok/<name>.png` | a TikTok chat smiley (`[laughcry]`, `[heart]`...), which TikTok sends as a word |
| `icons/<name>.svg` | a [Lucide](https://lucide.dev) icon in white; `icons/<rrggbb>/<name>.svg` in that color |
| `cover` | the cover of the song, where the player hands it over as a picture (Windows) |
| `fonts.css`, `fonts/<name>.woff2` | the fonts that come with Streamerz. Every page has them already: write the name in `font-family` |
| `guide` | this guide, as a page |
| `streamerz.d.ts` | the types of `window.streamerz`, for an editor (a new overlay gets a copy in its folder) |

## Style

An overlay should look like somebody made it for this streamer. What makes one look generated is always the same:
the system's font, dark rounded boxes with a thin border and a blur, a purple to blue gradient, a glow, small
capitals with wide spacing, an icon in every corner. Take those out first. Then:

- **Start from a thing, not from a colour.** A postcard, a cinema ticket, a cassette, a shop sign, a recipe card, a
  comic page. The countdown is a postmark or a candle, the name is a luggage tag, an alert is a card that turns over.
- **Lettering carries the style.** One font with character for titles, a readable one for chat, a handwritten one for
  names at most. 32 come with Streamerz, by name, with nothing to install (`overlay_look` lists them with what each
  looks like); `overlay_art` brings any other of Google Fonts into the overlay's files.
- **Use real pictures.** Old prints, engravings, photos of paper, wood and cloth. `overlay_art` searches those in the
  public domain or CC0, cuts a drawing out of its paper, and writes `CREDITS.txt`. Never take one with a licence you
  don't know, and never load one from the internet while live.
- **Few colours, always the same.** Two from the streamer (My look), the ink and the paper of the style. A setting
  follows My look with `"look"` in its declaration: `name`, `socials`, `main`, `second`, `display`, `text` or `hand`.
- **Be uneven.** Turn a card by one degree, let a flower come over the frame, cut the paper badly. Not everything
  centred, not everything the same size.
- **Let it move as the thing would.** Paper drops and settles, a card turns, pixels move in steps, ink fades in. When
  nothing happens, nothing moves but the background.
- **Leave the game alone.** Over a game: the camera, a name and passing alerts. The rows of names are for the scenes
  where the streamer talks.
- **Read it from far away.** Chat at 24 px or more (40 px on a tall canvas), 4.5:1 of contrast, nothing over the face.

```json
{"name": "main", "label": "Main colour", "kind": "color", "default": "#f2674f", "look": "main"}
```

## Topics

| Topic | Value |
| --- | --- |
| `viewers` | `{twitch, youtube, kick, tiktok, total}`. A platform that is not connected is `null`. The counts are read once a minute while a page listens. |
| `ad` | While Twitch plays an ad: `{running: true, duration, endsAt, isAutomatic, startedAt}`; when it ends `{running: false}`. `endsAt` is in milliseconds. |
| `song` | The song of the Spotify app on this computer (see `streamerz.song`), or `{playing: false}` when it is closed. |
| any name | Set by the **Overlay** sub-action (topic and value), a page (`streamerz.publish`) or the MCP tool `overlay_publish`. |

To show a game score or a goal, make an action that runs on the right trigger and ends with an Overlay
sub-action. To make a page do something once (start a poll, spin a wheel), set a topic from an action
and let the page act when it changes: the Poll and Prize wheel examples do that from a chat command.

## For assistants (MCP)

An assistant builds, tries and shares an overlay with no window at all:

1. `overlay_examples` lists the examples (each a good starting point); with `add` it installs one, and
   `overlay_read` with `file` gives the text of any of its files.
2. `overlay_save` makes an overlay or changes one in one call: its files as text (`files`) or base64
   (`filesBase64`), its `settings`, `values`, `permissions`, `pages`, `test`, and `connect` to give it
   a group of actions. Its answer has the pages' addresses and `checks`, what to fix before sharing.
3. `overlay_shot` opens a page in a browser of this computer with no window, sends it `test` rounds of
   made-up data, and gives a PNG with what its console said and its script's errors (with the line of
   the file); the picture also comes back in the answer as an image. `obs_stage_shot` draws the OBS
   scene the overlay will sit in, from its layout alone (a silhouette for the camera, test patterns
   for captures, the real overlays in place), and `obs_layout` gives the same scene as numbers.
   `overlay_test` sends made-up data (or exactly the events and topics given) to the pages
   already open; `overlay_inspect` says what the open pages listen to, got and logged.
   `overlay_draft` changes settings without saving them: only pages opened as a preview (`?preview=1`)
   show the draft, until it is saved (every page, OBS too) or reverted.
   `overlay_look` reads and sets My look; `overlay_art` finds free pictures and fonts and puts them into an overlay
   (see "Style").
4. `overlay_add_to_obs` makes the browser source in OBS; `overlay_connect` connects a group of actions
   (or disconnects it); `overlay_rename` renames an overlay (and its connected group); `overlay_delete` deletes a file or the whole overlay.
5. Actions are built with `describe`, `new_action` and `save` (their `group` is the overlay's name), and
   tried with `fire_trigger` and `inject_chat`.
6. `template_check`, `template_export`, `template_inspect` and `template_import` share it as a
   `.streamerz` file. `overlay_publish` sets a topic.

The same is the WebSocket request `StreamerzOverlay` with an `op` (`list`, `read`, `save`, `rename`,
`delete`, `test`, `inspect`, `obs`, `connect`, `disconnect`, `examples`, `add_example`, `shot`). The Overlays page
is `core_view` and `core_action` with the domain `overlays`, and its forms are `entity_form` kinds
`overlay:new`, `overlay:import`, `overlay:rename:<row>`, `overlay:settings:<row>`, `overlay:page:<row>`,
`overlay:connect:<row>` and `overlay:export:<row>`.

### Building a whole look (scenes, overlays and alerts)

A request like "starting soon, just chatting, games, reacts, ending soon and BRB, horizontal and
vertical, linked, with alerts and a camera frame" is one job, done in this order:

1. `stream_studio` with `refresh: true`: note the scenes that already exist, whether there is a
   vertical canvas, and the camera input's name.
2. Start from a theme: `overlay_examples` lists them (the `theme-` examples), each a whole look with
   one page per element in both sizes (`background`, `starting`, `brb`, `ending`, `frame`, `labels`,
   `alerts`, `chat`, and the same with `-vertical`) and a `scenes.json` saying which pages each scene
   has. Add the closest with `add`, set its settings (the streamer's name, socials, colours,
   countdown minutes) with `overlay_save`, and change its files there when the look asked differs.
   A look with no close theme is written the same way: one page per element, its own `scenes.json`. Read "Style"
   first, and find its pictures and fonts with `overlay_art` before writing any CSS.
3. If `setup_overview` shows the HTTP server off, turn it on with `core_action` (domain
   `integrations`, action `http.enable`): OBS loads the pages from it.
4. `stream_action` `studio.build` with `value: {overlay, camera}` makes every scene of the plan on the
   main canvas and its `Vertical` twin on the vertical canvas, links each pair, puts the pages in
   bottom to top (a page used in several scenes is one OBS source, shared), and fits the camera input
   named in `camera` where the plan's `@camera` says. It is asked once. Run it again after a change:
   it adds only what is missing. Its answer lists what it did and what failed. A plan can also be
   given inline as `scenes` (`[{name, layers, vertical, verticalName, camera, verticalCamera}]`,
   rectangles in pixels of a 1920x1080 or 1080x1920 canvas).
5. `overlay_shot` each page with test data, `obs_stage_shot` both canvases, `overlay_test` the
   alerts. Fix what looks wrong before you finish.
6. Finish with the scenes, sources and overlay pages created, by name, and how to check them.

Single changes use `scene.create` (with `name` and `canvasId`), `scene.link` (`itemId` the main
scene, `canvasId` the vertical canvas, `verticalId` the vertical scene) and `layer.create`
(`kind: "overlay"` with `group` and `file`, or `kind: "existing"` with `sourceId` to share one).

Random backgrounds that must never repeat: seed from `crypto.getRandomValues` at load and keep
drawing new random values as it runs (no fixed loop, no recorded clip). Draw on a `<canvas>` at a
modest frame rate (about 20 fps) so OBS stays light.

## Development checks

`node dev/test-overlays.mjs` checks a scratch dev instance with WebSocket port 8095 and HTTP port 7495.
It needs Node with built-in WebSocket support and Chromium. It adds test groups and an action, so use
an isolated development configuration. It checks live topics and events, viewer totals, ad expiry,
settings, group export/import, local HTML, and refused foreign origins. Screenshots go to
`/tmp/szoverlay`.

`node dev/test-examples.mjs` adds every example to the same kind of instance, opens each in Chromium,
feeds it with Test and made-up chat, tries its settings and commands, and checks that more than six
pages open at once all stay live. With the Spotify app running it also checks the real song.

Older event names such as `ObsStudio.SceneChanged`, `Inputs.KeyPress`, `Inputs.MouseClick`, `Twitch.FirstWords`, `StreamerbotRemote.*`, `Misc.ClipboardChanged` and `Webhook.CustomWebhook` still work, in subscriptions and in `streamerz.event`; the event arrives with its current name (`Obs.SceneChanged`).

## Reusable Studio layers

In **Overlays**, open **Examples**, add **Studio layers** and choose **Settings**.
Set **Camera name** to your channel and **Style** to **League** (a carved gilt frame, velvet and gold coins)
or **Minecraft** (logs, flowers and hanging signs).
Use **Add to OBS** on the individual pages, then move and resize them independently.
Each source listens for just the events it draws. **Clear chat overlay** removes messages
from this overlay. **Skip alert** advances its queue. Neither control moderates a channel.

| Page | Browser size | Placement |
| --- | --- | --- |
| `chat.html` | 520x352 | Align the bottom edge above the HUD. Three messages fit. |
| `alerts.html` | 720x160 | Center it above the action. In portrait, put it below the camera plate. |
| `frame.html` | 480x336 | Place it over a 480x278 camera, bottom edges together. The frame covers the camera's edges. For portrait, set 1080x680 over a 1080x608 camera with the name below, top edges together. |
| `index.html` | 1920x1080 or 1080x1920 | Optional full layout for a single source. Leave it out when using the separate layers. |

Use **Existing source** in the second scene to share the same feed, queue and style.
Each scene item has its own transform. If the same page needs two styles or different
browser dimensions, make two browser sources and name them by purpose, such as
`(Minecraft) Chat` and `(League) Chat`. Changing a shared URL changes every use of that input.

A URL can pin one source's style while the rest follow Settings. Append
`?style=Minecraft` or `?style=League`. If the address already includes a question mark,
keep its mark and append `&style=Minecraft`. On the camera frame, use `plate=top`
or `plate=bottom`. For example, use
`http://127.0.0.1:7474/overlays/Studio%20layers/frame.html?style=League&plate=bottom`
with the default local server. The older style names Rift and Overworld also work.
An unrecognized style follows Settings. The example files live in `assets/examples/studio/files/`.

### Checking a composition with MCP

1. Read `stream_studio` and `obs_layout` first. Record the target canvas, scene, dimensions
   and inputs already reused. Check what is on air, including linked scenes. Ask which
   game information should stay visible, where the camera goes and whether to hide the map.
2. Prefer one source per element that moves, changes style or hides independently.
   Use `layer.create` with `kind: "existing"` for a shared input. Keep the camera and
   gameplay separate. For an isolated HUD, use `cutout.begin`, review the crop, mask
   and destination with `cutout.plan`, then apply the approved plan to a clone.
   A clone follows the gameplay. A filter on the original changes all its uses.
3. Start from the closest `overlay_examples` entry. Read the current settings with
   `overlay_read` before changing them. When adding a style, extend the existing
   `choice` options, keep the saved default and preserve unrelated settings.
   Use `overlay_draft` for a preview. Keep a shared palette and text scale across
   the pages, with a contrasting surface behind text. Reserve clear space around
   the face, HUD, captions and focal action.
4. Check `overlay_shot` with an empty state and with test data. Review the small
   display size as well as full resolution. Try a long name, several chat lines,
   a burst of alerts, a cleared message and a skipped alert. A clear or skip
   affects all pages of the group, so use a separate test group for rehearsals.
5. Compare both layouts with `obs_stage_shot` over bright, dark and busy backgrounds.
   Check collisions and clipping with outlines on, then readability with them off.
   The stage uses substitutes for private video. Confirm the real camera, masks and
   filter edges in the local OBS preview before using the scene on air. Do not
   switch program to inspect a scene.

To rehearse off air, call `overlay_test` with
`{"overlay":"Studio layers","topics":{"studio.sample":"raid"}}`.
All open pages of this group receive the test. The chat page shows three temporary
lines from made-up viewers. The alert page shows the raid.
Try `follow`, `sub`, `gift`, `cheer` or `donation` for another alert. An ordinary
topic publication cannot trigger the sample.

### Full layout reference

Coordinates are left, top, width and height in canvas pixels. HUD rectangles
refer to a 1920x1080 gameplay input. Adjust them for the game's HUD scale.
For example, creative mode can omit hearts and armor. Check the game before
selecting an area. The camera covers the minimap in the landscape League layout.

| Scene | Camera | HUD crop | HUD destination |
| --- | --- | --- | --- |
| League landscape | 1440, 802, 480, 278 | None | Original HUD |
| Minecraft landscape | 28, 800, 432, 248 | None | Original HUD |
| League portrait | 0, 0, 1080, 540 | 531, 920, 584, 160 | 0, 1624, 1080, 296 |
| Minecraft portrait | 0, 0, 1080, 540 | 589, 874, 742, 206 | 0, 1620, 1080, 300 |

In the full portrait layout, start gameplay at y=620 and fill the space down to
the HUD. Keep the browser source above the camera, gameplay and HUD clones.

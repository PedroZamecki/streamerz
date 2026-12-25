# Stream page: what each platform allows

A study of the Stream page (`src/core/stream.rs`), platform by platform: what the platform lets an app
read and change, how fresh it can be and what it costs, what the page did before 1.9.0, and what changed.
The platform answers below were read on 2026-11-15 from the owner's own channels (all off air) with
`platform_api` (MCP) and `dev/stream-check.mjs`; what needs a live is marked "to verify live".

## What was wrong (before 1.9.0)

- No card said whether the platform was live, since when, or how many were watching.
- Off air, Twitch's ad line read "Ready. 0 snoozes left." (Twitch keeps the schedule at zero then), and
  Run ad, Snooze, Add marker and Create clip were all enabled: each fails off air. YouTube's and Kick's
  Run ad were enabled off air too.
- The page refreshed only when something else redrew it, and asked again at most every 30 seconds.
  A title or category changed in Twitch's or Kick's dashboard didn't show until then, though both
  platforms already push that change to Streamerz (EventSub `channel.update`, Pusher `LivestreamUpdated`).
- Platforms were read one after another, and a multi-platform change ran one platform after another.
- YouTube's title came from downloading the whole watch page (around 1 MB of HTML) on every read. Its
  description and tags were never read back ("it costs quota": a read costs 1 unit of 10,000 a day), so
  the form started empty and the category and privacy weren't shown. The ready broadcast on the test
  channel was **private**, which nothing on the page said.
- Kick's tags were read from a field Kick's channel answer doesn't have (`custom_tags` is on the live).
  Kick's ad status answered 401 (a login from before the ads permission) and the page hid it silently.
- TikTok's card said "TikTok doesn't share its title", but the room lookup the chat makes says it.
- Saving the all-platforms form sent every prefilled value again to every platform, including
  YouTube's 50-unit `videos.update`, even when nothing changed there.

## Twitch (Helix and EventSub)

| | How | Cost, freshness |
|---|---|---|
| Title, category, tags, language, content labels, branded content, delay | `GET channels` | One request; pushed by EventSub `channel.update` (title, category, language, labels) |
| Live, started at, viewers, thumbnail | `GET streams` (empty off air) | One request; `stream.online`/`offline` pushed; viewers polled (no push) |
| Ads: next, last, length, snoozes, pre-roll free time | `GET channels/ads` (`channel:read:ads`) | Owner only (Affiliates and Partners); `channel.ad_break.begin` pushed immediately; all zeros off air |
| Followers, subscribers, goals, hype train | `channels/followers`, `subscriptions`, `goals` | Not on this page (Chat and overlays) |
| Change | One `PATCH channels` (title, game, tags, language, delay, labels, branded), commercial, snooze, marker, clip | Owner only; ads, snooze, marker and clip need a live |

Limits: title 140 characters, 10 tags of up to 25 letters and digits, delay 0 to 900 seconds (Partners). 800 requests a minute.

## Kick (official API and Pusher)

| | How | Cost, freshness |
|---|---|---|
| Title, category, live, start, viewers, mature flag, language | `GET /channels` (the `stream` object) | Title and category come back **empty off air** (seen); pushed by Pusher `LivestreamUpdated`, `StreamerIsLive`, `StopStreamBroadcast` |
| Tags | `GET /livestreams?broadcaster_user_id=` (`custom_tags`) | Only while live (to verify live) |
| Off air: the last live (title, category, tags, start) | `GET kick.com/api/v2/channels/{slug}/videos`, public, no login | At most every 10 minutes per channel. A change made here off air shows as the next live's until one starts |
| Ads | `GET /ads/ad-break-status` (`ads:read`) | A login from before 1.x lacks the scope: 401; `opted_in: false` disables ad controls |
| Category lookup | `GET public/v2/categories?name=` with fallback `GET /categories?q=` | Resolves category id before one batched `PATCH /channels` |
| Change | One `PATCH /channels` (title, category id, custom tags), `POST /ads/ad-break` (7 to 90 s) | Owner only |

Kick's webhooks (`livestream.status.updated`, `livestream.metadata.updated`) need a public HTTPS
address, which a desktop app doesn't have; Pusher covers the same.

## YouTube (Data API v3)

10,000 units a day per project. A list costs 1 unit, `videos.update` and `thumbnails.set` 50.

| | How | Cost |
|---|---|---|
| The live, testing or next broadcast; state, privacy, scheduled start, latency, DVR, auto-start/stop | `liveBroadcasts.list part=snippet,status,contentDetails mine=true` | 1 |
| Title, description, tags, category, privacy, made for kids, viewers, likes | `videos.list part=snippet,status,liveStreamingDetails,statistics` | 1 |
| Stream health (good, ok, bad, no data), issues, and CDN resolution/frame rate | `liveStreams.list part=status,cdn` on the bound stream | 1, during `live`, `liveStarting`, `testing`, and `testStarting` |
| Change title, description, tags, category, privacy | `videos.update` (with cached broadcast id) | 50 |
| Thumbnail | `thumbnails.set` (with cached broadcast id) | 50 |
| Create or schedule | `liveBroadcasts.insert` | Explicit action |
| Link an existing encoder key | `liveStreams.list` for reusable keys, then `liveBroadcasts.bind` for the selected broadcast | Lists use only the key name and resource ID |
| Go live | Check the selected broadcast and its bound stream, then `liveBroadcasts.transition` once the stream is active | Explicit action |
| Latency, DVR, auto start and stop | Read from `contentDetails` | Displayed on card; `liveBroadcasts.update` stays separate |
| Ad | `liveBroadcasts.cuepoint` (with cached broadcast id) | Monetized channels, while live |

There is no push: the chat reader notices a live starting and ending. YouTube cooldown (`300s`,
plus `30s` open cooldown) is recorded only on a successful read so transient errors retry on next view,
and cached `broadcast_id` avoids extra lookups during updates, thumbnails, and cuepoints. Someone
else's channel has no API access: its title and viewers come from the watch page, as before. Off air,
its next live (scheduled) or else its last one comes from the channel's lives playlist (`UULV` and the
id after `UC`): `playlistItems.list` and `videos.list`, 2 units.

Create broadcast works on a live-enabled channel connected through Google. It starts with Private
visibility and requires an audience choice. Leave the start time blank to prepare it now or enter a
local date and time to schedule it. Auto-start is off. Stop when the encoder stops is on by default.
Connect OBS or another encoder with the linked YouTube stream key, start sending video, then click
Go live. If the channel has no reusable key, use Studio to set it up first. See [YouTube's broadcast
lifecycle](https://developers.google.com/youtube/data/live/life-of-a-broadcast).

YouTube Studio's channel permissions let an invited Manager or Editor manage broadcasts in Studio.
The broadcast API uses the channel authorized through OAuth. Google documents acting on behalf of
another channel only for eligible YouTube CMS partners. The Stream page links to YouTube Studio
for delegated broadcast management.
[YouTube channel permissions](https://support.google.com/youtube/answer/9481328?co=GENIE.Platform%3DDesktop&hl=en),
[broadcast creation API](https://developers.google.com/youtube/data/reference/rest/v3/liveBroadcasts/insert).

## TikTok (no public API)

| | How | Notes |
|---|---|---|
| Title, start, viewers, paused state, likes, gift coins | `api-live/user/room` (the chat's room lookup), live event counters | Paused state updates immediately from `streamPaused`/`streamResumed` |
| Off air: the last live's title and start | The same room lookup, no login: an ended room keeps its title | At most every 10 minutes per channel |
| Change the title | Browser extension, `webcast/room/update_room`, as the account logged in there | Off air it's saved for the next live (`tiktok.nextTitle`) and set when that live starts (tried 6 times, 10 s apart, while the extension gets ready) |

Category and tags have no API at all.

## OBS Studio (zero-cost output status)

Already-connected OBS instances are queried with `GetStreamStatus` when the Stream page refreshes (no
extra connections or background timers) and woken by `StreamStateChanged` / `Disconnected`. The summary
shows standby, streaming, dropped frames, congestion warnings, reconnecting, or stopped while a platform
is live.

When OBS starts or stops a stream, connects, or a multistream output starts or stops, Streamerz reads
which platforms its outputs send to (the same detection as the Stream page). While OBS streams to
TikTok or YouTube and that platform's live isn't found yet, its chat is checked every 10 s (every
20 s after 3 minutes) until it connects, instead of the usual 90 s (TikTok) or 30 s (YouTube). YouTube
also asks its API for your broadcast every minute instead of every 5. The checks write nothing to the
log; after 3 minutes one warning says the live still isn't there, once per stream.

## What changed in 1.9.0

- Each card says Live (since when, how many watch: the chat's count, else the platform's), Testing
  (YouTube pre-live ingest check), Paused (TikTok), Not live, or why it can't change anything. Viewer
  counts are polled while the Stream page is open, as on Chat.
- Ads, snooze, marker and clip are off with "Checking accounts and stream..." before the initial read
  finishes, "Only while live." when a platform is off air, and channel ineligibility reasons when Twitch
  is not Affiliate/Partner or Kick has `opted_in: false`. The ad line shows pre-roll free time, last ad
  time and duration, and immediate EventSub `channel.ad_break.begin` status.
- Twitch `channel.update` (including language and content labels) and Kick `LivestreamUpdated` update the
  card at once, with no request; a live starting or ending and TikTok pause/resume do too. Twitch and
  Kick are read every minute while the page is open, YouTube every 5 minutes (with a 30-second tab-reopen
  cooldown; recorded only on success) unless Refresh is pressed, something changes, or a live starts or ends.
- Platforms are read side by side, and Twitch/Kick metadata + category + tags changes batch into a single
  `PATCH` per platform instead of three sequential calls.
- YouTube is read through the Data API (2 units off air, 3 while testing or live) instead of the watch
  page: title, description, tags, category, privacy, scheduled start, Made for Kids, latency, DVR,
  auto-start/stop, likes, viewers, stream health and CDN video format. The cached `broadcast_id` is
  reused for `videos.update`, `thumbnails.set`, and `liveBroadcasts.cuepoint`.
- Kick reads its tags from the live, surfaces mature-audience and language metadata, and says when its
  login lacks the ads permission.
- TikTok shows the live's title, start, paused state, likes, and coins from already-tracked room/stream state.
- OBS connected output health (`GetStreamStatus`) is summarized cleanly when OBS is already connected.
- A value the platform already shows isn't sent again; a form that changes nothing says so.

## Testing

- Unit tests parse real (trimmed) answers from each platform, check initial-read and off-air guards,
  batched Twitch/Kick updates, EventSub/Kick/TikTok/OBS hooks, YouTube quota pacing and cached broadcast
  IDs, and that unchanged values aren't sent (`core::stream::tests`).
- `platform_api` (MCP, dev mode) and the `StreamerzPlatformApi` request make one raw platform call
  through Streamerz's own login, so a test sees what the platform says without copying a token.
- `node dev/stream-check.mjs` reads the page and each platform directly (GETs only) and fails where
  they disagree: title, category, tags, live/testing state, delay, and YouTube's privacy. Run it with the
  platforms connected on a dev instance, off air and again while live.

## Expanded editors

The owner approved the additional supported fields. Twitch's card editor offers language, partner stream
delay (0 to 900 seconds, shown for partners or when non-zero), branded content and the six content
labels Helix can change. Twitch assigns MatureGame from the category; that label is read (and shown in
the card summary) but never sent in a change. Only changed labels are enabled or disabled. YouTube's
editor and the combined form offer category and privacy. These changes share one `videos.update` with
title, description and tags. Current writable snippet and status fields are preserved; read-only fields
are excluded. Switching to public or unlisted clears a publishing schedule, which is explained on the
privacy field. An unchanged save still sends no write. The page names live platforms, adds viewer counts only when every live platform has one, shows connected OBS stream
status, and offers Accounts beside Kick's ads permission notice.

Sources checked for these additions on 2026-11-15:
[Twitch channel updates](https://dev.twitch.tv/docs/api/reference/channels),
[Twitch content labels](https://dev.twitch.tv/docs/api/reference/ccls),
[YouTube video updates](https://developers.google.com/youtube/v3/docs/videos/update).

## Live acceptance

Live testing is deferred at the owner's request. The implementation and fixture tests do not count as
live acceptance. The owner will fill in the platform checklist in [UNTESTED.md](UNTESTED.md) after testing.
Kick live tags, TikTok's room title/paused/title writes, YouTube's testing/live stream health and
live-only actions remain unverified against a live broadcast.

## 1.14.0 redesign

Stream names the live platforms first. The cards show title, category, tags and platform details,
then the actions for that channel. Offline tools explain when they become available. Disconnected
accounts share one setup section. The combined editor and ad form appear when they have a target.

The following additions are a design for the core and MCP. They are not implemented yet. The examples
show proposed additions to the `stream` view. The core supplies translated copy, eligibility, targets
and results. The window renders the same snapshot that MCP reads. Use existing sections, Health, form
fields, notices and confirmation dialogs. Keep the summary and primary action above the cards. At
620 px, stack the action below the summary, use one column, wrap buttons and put each result under its
step. At full width, use two cards per row and put short results beside their steps. Keep long reasons
visible. Use the shared date helpers for scheduled times.

### Go live everywhere and End everywhere

One primary control opens a review. Show Go live everywhere when all selected destinations are stopped.
Show End everywhere when any is active, including a still-running encoder. For a partial start, also
offer Retry failed in the result. If the state is uncertain, offer Review streams and check again
before choosing a direction. The initial click never starts an encoder or ends a broadcast.

```json
{
  "everywhere": {
    "button": {"id":"everywhere.review","label":"Go live everywhere","icon":"radio","primary":true},
    "operation":"start","reviewId":"r7","phase":"review",
    "confirm":{"id":"everywhere.confirm","label":"Start selected streams","enabled":true},
    "cancel":{"id":"everywhere.cancel","label":"Cancel"},
    "targets":[
      {"platform":"youtube","channelId":"ch1","channel":"Studio A","selected":true,"state":"ready",
       "broadcastId":"video1","title":"Sunday show","privacy":"unlisted",
       "steps":[
         {"id":"input","label":"Check the linked stream key","state":"done"},
         {"id":"encode","label":"Start OBS Main","connectionId":"obs1","outputId":"out1","vertical":false,"state":"ready"},
         {"id":"video","label":"Wait for YouTube to receive video","state":"pending"},
         {"id":"publish","label":"Go live on YouTube","state":"pending"}
       ]},
      {"platform":"tiktok","channelId":"ch2","channel":"Studio A","selected":false,"state":"blocked",
       "steps":[{"id":"portrait","label":"Start vertical output","connectionId":"obs1","outputId":"out2",
                 "vertical":true,"state":"blocked","reason":"This output needs manual control in OBS."}]}
    ]
  }
}
```

- Discover outputs through `outputs.rs` on already connected OBS instances. Apply preferences, include
  vertical canvases, and group by destination. Show ignored, unmapped, ambiguous and manual outputs
  explicitly. Never silently omit a required destination. Block confirmation until each selected target
  is ready or the user explicitly excludes it. Explain shared outputs and couple their selections.
- Use `StreamerzCoreAction` in domain `stream` for review, confirm, cancel and retry. Confirm takes
  `reviewId` and selected target IDs (use platform plus channel ID, not a display name). Recheck
  connection, output IDs, channel, broadcast, privacy and binding against that snapshot. Require a new
  review on changes. For example, send
  `{"request":"StreamerzCoreAction","domain":"stream","action":"everywhere.confirm","reviewId":"r7","selected":[{"platform":"youtube","channelId":"ch1"}]}`.
  Repeated confirmation returns the same operation. Cancel before confirmation
  discards the review. Closing progress never implies cancellation.
- Start each selected inactive output once per connection with `change_required`. Respect its main
  output ordering. For YouTube, verify the agreed binding before starting OBS. Wait for active ingest,
  then use the existing guarded transition or observe auto-start. Warn before starting any output
  that can publish automatically. End review lists affected live titles, shared outputs and auto-stop.
  Complete the selected YouTube broadcast explicitly when necessary and stop selected outputs, checking
  auto-stop separately. Skip already satisfied steps. Never stop unrelated outputs on failure.
- Update the existing view on events and explicit refresh. Acknowledgement alone leaves a step pending.
  Distinguish encoder activity from confirmed platform state. Bound waits, then show unconfirmed with
  Check again. Keep successful rows visible after partial failure. Retry only unresolved steps after
  checking actual state. No background polling or new connection while idle.

```json
{
  "everywhere": {
    "operation":"stop","phase":"partial","reviewId":"r8",
    "button":{"id":"everywhere.review","label":"End everywhere","icon":"square"},
    "targets":[{"platform":"youtube","channelId":"ch1","state":"unconfirmed",
      "steps":[{"id":"encode","state":"done","result":"OBS stopped sending video."},
               {"id":"finish","state":"unconfirmed","result":"YouTube has not confirmed the end.",
                "action":{"id":"everywhere.check","label":"Check again"}}]}],
    "retry":{"id":"everywhere.retry","label":"Retry failed"}
  }
}
```

### YouTube Live setup

Keep one editable Live setup per authorized channel. Offer Use last live to capture the latest
completed broadcast and its video metadata into a preview. Saving replaces that channel's preset
only after review. Never overwrite edits on refresh. Without a prior live, offer a blank setup with
Private selected and require an explicit audience choice. Keep Create broadcast for one-off events.

```json
{
  "liveSetup": {
    "channelId":"ch1","revision":4,"sourceBroadcastId":"previous",
    "title":"Sunday show","description":"Weekly recap","categoryId":"20","tags":["games"],
    "privacy":"private","madeForKids":false,"latency":"low","dvr":true,
    "autoStart":false,"autoStop":true,"thumbnail":{"assetId":"cover1","name":"Cover.png"},
    "playlistId":"list1","streamId":"input1",
    "streamOptions":[{"id":"input1","label":"Main encoder"}],
    "playlistOptions":[{"id":"list1","label":"Weekly shows"}],
    "studioTasks":{"gameTitle":true,"dualFormat":true,"verticalKey":true},
    "buttons":[
      {"id":"setup.capture","label":"Use last live"},
      {"form":"stream_youtube_setup","id":"setup.edit","label":"Edit live setup"},
      {"id":"setup.prepare","label":"Prepare next live","primary":true}
    ]
  }
}
```

Use form fields for all saved values. Resolve reusable inputs by resource ID and show only their
names. Never send or store raw key values. Ask for a missing thumbnail, playlist, audience or key
instead of guessing. Validate field combinations and ownership before creation. Display visibility
and auto-start beside Prepare next live, especially when an encoder is already sending video.

Prepare next live creates one upcoming broadcast, applies video metadata, binds the chosen reusable
input, uploads the saved thumbnail and adds the video to the chosen playlist. Omit optional steps
when unset. Reuse the existing creation and binding checks. Persist the new broadcast ID as soon as
creation succeeds. Resume that draft after failure or restart. For an uncertain creation result,
reconcile upcoming broadcasts before another insert. Show an existing draft with Open or Resume,
and require an explicit choice to create another. Preparation never starts OBS or requests a live
transition. Block preparation if auto-start could immediately publish to an active input.

```json
{
  "preparedLive": {
    "broadcastId":"video1","channelId":"ch1","revision":4,"state":"needsStudio",
    "title":"Sunday show","privacy":"private","scheduledAt":null,
    "steps":[{"id":"create","state":"done"},{"id":"metadata","state":"done"},
             {"id":"bind","state":"done"},{"id":"thumbnail","state":"done"},{"id":"playlist","state":"done"}],
    "studio":{"title":"Finish in YouTube Studio",
      "button":{"id":"setup.studio","label":"Open YouTube Studio","icon":"external-link"},
      "url":"https://studio.youtube.com/video/video1/livestreaming",
      "tasks":[{"id":"gameTitle","label":"Choose the game title","checked":false},
               {"id":"dualFormat","label":"Enable dual format","checked":false},
               {"id":"verticalKey","label":"Choose the vertical stream key","checked":false}]}
  }
}
```

The public API sets the category, but cannot choose the game title, enable dual format or choose its
vertical key. Remember requested tasks in the preset. Reset their checks for every new broadcast.
Open Studio on that broadcast. Record manual completion per broadcast with `setup.studio_done` and
show it as user-confirmed. Keep unfinished tasks in the start review. An OBS vertical output alone
cannot confirm YouTube dual format. Expose capture, save, prepare, retry and Studio actions through
the same core forms and actions as the window, scoped by channel, revision and broadcast ID.

### TikTok next live title

Off air, separate the last live's title from the editable Next live title. Read the existing
`tiktok.nextTitle` and use the existing title form. Require a matching browser account. While live,
show the current title and its normal Edit action. Distinguish saved, applying, applied and failed.
Keep the intended title on failure, show the reason and offer Retry. Use the existing extension
attempts and live-start event. Saving while offline must not open a browser or start a live.

```json
{
  "nextLiveTitle": {
    "label":"Next live title","value":"Friday Q&A","state":"saved",
    "help":"The browser extension applies this title when your next live starts.",
    "button":{"id":"tiktok.edit","form":"stream_info.tiktok","label":"Edit","enabled":true},
    "reason":null,"result":null
  }
}
```

Acceptance fixtures should cover mixed output states, stale reviews, duplicate confirmation, manual
vertical setup, missing reusable keys, a failed bind resumed without a second insert, changed channels,
an offline TikTok save and an extension failure. Check each at 620 px and full width in both locales.

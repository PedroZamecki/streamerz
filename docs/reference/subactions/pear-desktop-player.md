# Integrations / Pear Desktop / Player (sub-actions)

## Play

- Kind: sub-action
- Code: 99911
- Type: PearPlay
- Category: Integrations/Pear Desktop/Player
- Needs: Pear Desktop connected

Starts playback. This is a Streamerz extension.

### Fields

No settings. Uses the connected Pear Desktop.

### Arguments

- `pearOk`: `true` or `false`, as text.
- `pearError`: empty on success, or why it failed.
- `pearResult`: what Pear Desktop answered (`true` for a plain command), or null when it failed.

## Pause

- Kind: sub-action
- Code: 99912
- Type: PearPause
- Category: Integrations/Pear Desktop/Player
- Needs: Pear Desktop connected

Pauses playback. This is a Streamerz extension.

### Fields

No settings. Uses the connected Pear Desktop.

### Arguments

- `pearOk`: `true` or `false`, as text.
- `pearError`: empty on success, or why it failed.
- `pearResult`: what Pear Desktop answered (`true` for a plain command), or null when it failed.

## Toggle Playback

- Kind: sub-action
- Code: 99913
- Type: PearTogglePlayback
- Category: Integrations/Pear Desktop/Player
- Needs: Pear Desktop connected

Plays when paused, pauses when playing. This is a Streamerz extension.

### Fields

No settings. Uses the connected Pear Desktop.

### Arguments

- `pearOk`: `true` or `false`, as text.
- `pearError`: empty on success, or why it failed.
- `pearResult`: what Pear Desktop answered (`true` for a plain command), or null when it failed.

## Next Track

- Kind: sub-action
- Code: 99914
- Type: PearNextTrack
- Category: Integrations/Pear Desktop/Player
- Needs: Pear Desktop connected

Goes to the next song in the queue. This is a Streamerz extension.

### Fields

No settings. Uses the connected Pear Desktop.

### Arguments

- `pearOk`: `true` or `false`, as text.
- `pearError`: empty on success, or why it failed.
- `pearResult`: what Pear Desktop answered (`true` for a plain command), or null when it failed.

## Previous Track

- Kind: sub-action
- Code: 99915
- Type: PearPreviousTrack
- Category: Integrations/Pear Desktop/Player
- Needs: Pear Desktop connected

Goes back to the previous song. This is a Streamerz extension.

### Fields

No settings. Uses the connected Pear Desktop.

### Arguments

- `pearOk`: `true` or `false`, as text.
- `pearError`: empty on success, or why it failed.
- `pearResult`: what Pear Desktop answered (`true` for a plain command), or null when it failed.

## Seek

- Kind: sub-action
- Code: 99916
- Type: PearSeek
- Category: Integrations/Pear Desktop/Player
- Needs: Pear Desktop connected

Moves within the song that plays. This is a Streamerz extension.

### Fields

| Field | Key | What it holds |
| --- | --- | --- |
| Seconds | `value` | `+10` goes 10 seconds forward, `-10` 10 back, and a plain number goes to that second. Variables are expanded. |

### Arguments

- `pearOk`: `true` or `false`, as text.
- `pearError`: empty on success, or why it failed.
- `pearResult`: what Pear Desktop answered (`true` for a plain command), or null when it failed.

## Set Volume

- Kind: sub-action
- Code: 99917
- Type: PearSetVolume
- Category: Integrations/Pear Desktop/Player
- Needs: Pear Desktop connected

Sets the volume. This is a Streamerz extension.

### Fields

| Field | Key | What it holds |
| --- | --- | --- |
| Volume | `value` | 0 to 100 (a `%` sign is allowed). Variables are expanded. |

### Arguments

- `pearOk`: `true` or `false`, as text.
- `pearError`: empty on success, or why it failed.
- `pearResult`: what Pear Desktop answered (`true` for a plain command), or null when it failed.
- `pearVolume`: the volume set.

## Change Volume

- Kind: sub-action
- Code: 99918
- Type: PearChangeVolume
- Category: Integrations/Pear Desktop/Player
- Needs: Pear Desktop connected

Turns the volume up or down from where it is. This is a Streamerz extension.

### Fields

| Field | Key | What it holds |
| --- | --- | --- |
| Change | `value` | How much to add, such as `10` or `-10`. The result stays between 0 and 100. |

### Arguments

- `pearOk`: `true` or `false`, as text.
- `pearError`: empty on success, or why it failed.
- `pearResult`: what Pear Desktop answered (`true` for a plain command), or null when it failed.
- `pearVolume`: the volume set.

## Toggle Mute

- Kind: sub-action
- Code: 99919
- Type: PearToggleMute
- Category: Integrations/Pear Desktop/Player
- Needs: Pear Desktop connected

Mutes or unmutes Pear Desktop. This is a Streamerz extension.

### Fields

No settings. Uses the connected Pear Desktop.

### Arguments

- `pearOk`: `true` or `false`, as text.
- `pearError`: empty on success, or why it failed.
- `pearResult`: what Pear Desktop answered (`true` for a plain command), or null when it failed.

## Add to Queue

- Kind: sub-action
- Code: 99920
- Type: PearAddtoQueue
- Category: Integrations/Pear Desktop/Player
- Needs: Pear Desktop connected

Finds a song and adds it to Pear Desktop's queue, then checks it landed where it was put. This is a Streamerz extension.

### Fields

| Field | Key | What it holds |
| --- | --- | --- |
| Song | `value` | A YouTube Music or YouTube link, a video id, or words to search. Playlists, channels and albums are refused. |
| Insert | `extra` | `end` for the end of the queue; empty puts it after the song requests waiting. |

### Arguments

- `pearOk`: `true` or `false`, as text.
- `pearError`: empty on success, or why it failed.
- `pearResult`: what Pear Desktop answered (`true` for a plain command), or null when it failed.
- `pearTitle`, `pearArtist`, `pearAlbum`, `pearVideoId`, `pearUrl`, `pearDurationMs`, `pearCover`: the song added.
- `pearPosition`: where it is in the queue.

## Remove from Queue

- Kind: sub-action
- Code: 99921
- Type: PearRemovefromQueue
- Category: Integrations/Pear Desktop/Player
- Needs: Pear Desktop connected

Removes a song from the queue. A song request it removes is forgotten too. This is a Streamerz extension.

### Fields

| Field | Key | What it holds |
| --- | --- | --- |
| Song | `value` | Its place in the queue (1 is next), or its video id or link. |

### Arguments

- `pearOk`: `true` or `false`, as text.
- `pearError`: empty on success, or why it failed.
- `pearResult`: what Pear Desktop answered (`true` for a plain command), or null when it failed.
- `pearTitle`, `pearArtist` and the other song values of the song removed.

## Clear Queue

- Kind: sub-action
- Code: 99922
- Type: PearClearQueue
- Category: Integrations/Pear Desktop/Player
- Needs: Pear Desktop connected

Empties Pear Desktop's queue and forgets the song requests. This is a Streamerz extension.

### Fields

No settings. Uses the connected Pear Desktop.

### Arguments

- `pearOk`: `true` or `false`, as text.
- `pearError`: empty on success, or why it failed.
- `pearResult`: what Pear Desktop answered (`true` for a plain command), or null when it failed.

## Get Current Track

- Kind: sub-action
- Code: 99923
- Type: PearGetCurrentTrack
- Category: Integrations/Pear Desktop/Player
- Needs: Pear Desktop connected

Reads the song that plays. This is a Streamerz extension.

### Fields

No settings. Uses the connected Pear Desktop.

### Arguments

- `pearOk`: `true` or `false`, as text.
- `pearError`: empty on success, or why it failed.
- `pearResult`: what Pear Desktop answered (`true` for a plain command), or null when it failed.
- `pearTitle`, `pearArtist`, `pearAlbum`, `pearVideoId`, `pearUrl`, `pearDurationMs`, `pearCover`: the song.
- `pearPlaying`: `true` or `false`, as text.
- `pearPositionMs`: how far into it.
- `pearResult` is null when nothing plays.

## Get Queue

- Kind: sub-action
- Code: 99924
- Type: PearGetQueue
- Category: Integrations/Pear Desktop/Player
- Needs: Pear Desktop connected

Reads what comes after the song that plays. This is a Streamerz extension.

### Fields

No settings. Uses the connected Pear Desktop.

### Arguments

- `pearOk`: `true` or `false`, as text.
- `pearError`: empty on success, or why it failed.
- `pearResult`: what Pear Desktop answered (`true` for a plain command), or null when it failed.
- `pearList`: "#1 Artist - Title | #2 ...".
- `pearCount`: how many songs wait.

## Search

- Kind: sub-action
- Code: 99925
- Type: PearSearch
- Category: Integrations/Pear Desktop/Player
- Needs: Pear Desktop connected

Searches YouTube Music. This is a Streamerz extension.

### Fields

| Field | Key | What it holds |
| --- | --- | --- |
| Words | `value` | What to look for. Variables are expanded. |

### Arguments

- `pearOk`: `true` or `false`, as text.
- `pearError`: empty on success, or why it failed.
- `pearResult`: what Pear Desktop answered (`true` for a plain command), or null when it failed.
- `pearTitle`, `pearArtist` and the other song values of the best match.
- `pearCount`: how many results.
- `pearResult`: every result.

## Like Song

- Kind: sub-action
- Code: 99926
- Type: PearLikeSong
- Category: Integrations/Pear Desktop/Player
- Needs: Pear Desktop connected

Likes the song that plays. A song already liked stays liked. This is a Streamerz extension.

### Fields

No settings. Uses the connected Pear Desktop.

### Arguments

- `pearOk`: `true` or `false`, as text.
- `pearError`: empty on success, or why it failed.
- `pearResult`: what Pear Desktop answered (`true` for a plain command), or null when it failed.

## Dislike Song

- Kind: sub-action
- Code: 99927
- Type: PearDislikeSong
- Category: Integrations/Pear Desktop/Player
- Needs: Pear Desktop connected

Dislikes the song that plays. This is a Streamerz extension.

### Fields

No settings. Uses the connected Pear Desktop.

### Arguments

- `pearOk`: `true` or `false`, as text.
- `pearError`: empty on success, or why it failed.
- `pearResult`: what Pear Desktop answered (`true` for a plain command), or null when it failed.

## Toggle Shuffle

- Kind: sub-action
- Code: 99928
- Type: PearToggleShuffle
- Category: Integrations/Pear Desktop/Player
- Needs: Pear Desktop connected

Turns shuffle on or off. This is a Streamerz extension.

### Fields

No settings. Uses the connected Pear Desktop.

### Arguments

- `pearOk`: `true` or `false`, as text.
- `pearError`: empty on success, or why it failed.
- `pearResult`: what Pear Desktop answered (`true` for a plain command), or null when it failed.

## Switch Repeat

- Kind: sub-action
- Code: 99929
- Type: PearSwitchRepeat
- Category: Integrations/Pear Desktop/Player
- Needs: Pear Desktop connected

Moves repeat on: off, all, one. This is a Streamerz extension.

### Fields

| Field | Key | What it holds |
| --- | --- | --- |
| Times | `value` | How many steps, 1 to 3 (empty is 1). |

### Arguments

- `pearOk`: `true` or `false`, as text.
- `pearError`: empty on success, or why it failed.
- `pearResult`: what Pear Desktop answered (`true` for a plain command), or null when it failed.

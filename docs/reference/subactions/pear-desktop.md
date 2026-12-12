# Integrations / Pear Desktop (sub-actions)

Pear Desktop plays YouTube Music. Streamerz talks to its API Server plugin, which has to be on, and to the address it was approved for. A failed step also fires Pear Desktop Error.

## Pear Desktop Song Request

- Kind: sub-action
- Code: 99910
- Type: PearSongRequest
- Category: Integrations/Pear Desktop
- Needs: Pear Desktop connected

Takes song requests from chat for Pear Desktop's queue, with the same rules as the Spotify one. The Pear Desktop song requests template sets it up with a group whose settings drive every field. This is a Streamerz extension.

### Fields

| Field | Key | What it holds |
| --- | --- | --- |
| Operation | `operation` | `request` (the default), `remove`, `current`, `next`, `queue`, `pos`, `skip`, `voteskip`, `play`, `pause`, `volume`, `bansong` or `like`. |
| Song | `query` | A YouTube Music or YouTube link, a video id, or words to search. Playlists, channels and albums are refused. For `remove`, a moderator's `@name` or number; for `volume`, 0 to 100. |
| Insert | `insert` | `end` puts a request at the end of the queue; anything else puts it after the requests already waiting. |
| Who | `who` | The lowest role: `everyone`, `subscribers`, `vips`, `moderators` or `broadcaster`. |
| Requests open | `open` | `false` closes the requests: a request is refused with `msgClosed`. Empty: open. |
| Reply | `reply`, `replyDone` | What `pearReply` says when it worked (and when a vote or a volume finished). |
| Limits | `maxPerUser`, `maxPerSubscriber`, `unlimitedWho`, `maxLengthMs` | Songs per viewer (0 is no limit), for subscribers, the roles with no limit, the longest song. |
| Blocks | `blockExplicit`, `explicitWho`, `blockedUsers`, `blockedArtists`, `blockedSongs` | Explicit songs and who may still ask, then lists separated by commas. |
| Skipping | `skipOwn`, `skipCooldownMs`, `votesNeeded` | A viewer skips their own song, the wait between skips, the votes. |
| Replies to failures | `msgNotAllowed`, `msgNoQuery`, `msgNotFound`, `msgUnsupported`, `msgBlockedArtist`, `msgBlockedSong`, `msgExplicit`, `msgUnavailable`, `msgTooLong`, `msgDuplicate`, `msgMaxRequests`, `msgSkipCooldown`, `msgClosed`, `msgError`, `msgEmpty`, `msgNoPos`, `msgNoRemove`, `msgNoVolume` | What `pearReply` says for each; empty uses the plain text. |

### Arguments

- `pearQueued` and `pearOk`: `true` or `false`, as text.
- `pearReply`: what to say; empty when nothing should be said (a blocked viewer).
- `pearError`: why it failed, in words for the viewer.
- `pearTitle`, `pearArtist`, `pearAlbum`, `pearVideoId`, `pearUrl`, `pearDurationMs`, `pearCover`: the song.
- `pearRequester`, `pearRequestedBy`: who asked for it.
- `pearPosition`, `pearTimeToPlay`: where a request is in the queue (1 is next), and when it plays.
- `pearList`: for `queue` and `pos`, "#1 Artist - Title (@user) | #2 ...".
- `pearVotes`, `pearVolume`, `pearMaxLength`, `pearMaxRequests`, `pearPlaying`.

Each field can be a variable such as `%group.maxPerUser%`. Requests fire Song Requested, Song Request Refused, Song Request Taken Back, Song Skipped, Vote Skip, Song Blocked and Song Liked.

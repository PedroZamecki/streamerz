# Integrations / Pear Desktop (triggers)

## Connected

- Kind: trigger
- Code: 99940
- Type: PearConnected
- Category: Integrations/Pear Desktop
- Needs: Pear Desktop connected

Fires when Streamerz connects to Pear Desktop's API Server.

### When

Fires when Streamerz connects to Pear Desktop's API Server. This is a Streamerz extension.

### Fields

No settings. Enable the trigger on the action that should run.

### Arguments

No event-specific values.

## Disconnected

- Kind: trigger
- Code: 99941
- Type: PearDisconnected
- Category: Integrations/Pear Desktop
- Needs: Pear Desktop connected

Fires when the connection to Pear Desktop ends: it closed, the approval was taken back, or it was turned off.

### When

Fires when the connection to Pear Desktop ends: it closed, the approval was taken back, or it was turned off. This is a Streamerz extension.

### Fields

No settings. Enable the trigger on the action that should run.

### Arguments

No event-specific values.

## Error

- Kind: trigger
- Code: 99942
- Type: PearError
- Category: Integrations/Pear Desktop
- Needs: Pear Desktop connected

Fires when a Pear Desktop step or the connection fails.

### When

Fires when a Pear Desktop step or the connection fails. This is a Streamerz extension.

### Fields

No settings. Enable the trigger on the action that should run.

### Arguments

- `pearError`: what went wrong.

## Track Changed

- Kind: trigger
- Code: 99943
- Type: PearTrackChanged
- Category: Integrations/Pear Desktop
- Needs: Pear Desktop connected

Fires when another song starts in Pear Desktop.

### When

Fires when another song starts in Pear Desktop. This is a Streamerz extension.

### Fields

No settings. Enable the trigger on the action that should run.

### Arguments

- `pearTitle`, `pearArtist`, `pearAlbum`, `pearVideoId`, `pearUrl`, `pearDurationMs`, `pearCover`: the song.
- `pearPlaying`: whether it plays.

## Playback Started

- Kind: trigger
- Code: 99944
- Type: PearPlaybackStarted
- Category: Integrations/Pear Desktop
- Needs: Pear Desktop connected

Fires when Pear Desktop starts or resumes playing.

### When

Fires when Pear Desktop starts or resumes playing. This is a Streamerz extension.

### Fields

No settings. Enable the trigger on the action that should run.

### Arguments

- `pearTitle`, `pearArtist`, `pearAlbum`, `pearVideoId`, `pearUrl`, `pearDurationMs`, `pearCover`: the song.
- `pearPlaying`: `true`.

## Playback Paused

- Kind: trigger
- Code: 99945
- Type: PearPlaybackPaused
- Category: Integrations/Pear Desktop
- Needs: Pear Desktop connected

Fires when Pear Desktop pauses.

### When

Fires when Pear Desktop pauses. This is a Streamerz extension.

### Fields

No settings. Enable the trigger on the action that should run.

### Arguments

- `pearTitle`, `pearArtist`, `pearAlbum`, `pearVideoId`, `pearUrl`, `pearDurationMs`, `pearCover`: the song.
- `pearPlaying`: `false`.

## Song Requested

- Kind: trigger
- Code: 99946
- Type: PearSongRequested
- Category: Integrations/Pear Desktop
- Needs: Pear Desktop connected

Fires when a viewer's song request is added.

### When

Fires when a viewer's song request is added. This is a Streamerz extension.

### Fields

No settings. Enable the trigger on the action that should run.

### Arguments

- `pearRequester`: who asked. `pearTitle`, `pearArtist`, `pearVideoId`, `pearUrl`, `pearDurationMs`: the song, when known.
- `user`, `userName`, `userId`: the viewer.
- `pearPosition`, `pearTimeToPlay`, `pearRequestedBy`: where it is and when it plays.

## Song Request Refused

- Kind: trigger
- Code: 99947
- Type: PearSongRequestRefused
- Category: Integrations/Pear Desktop
- Needs: Pear Desktop connected

Fires when a song request is refused.

### When

Fires when a song request is refused. This is a Streamerz extension.

### Fields

No settings. Enable the trigger on the action that should run.

### Arguments

- `pearRequester`: who asked. `pearTitle`, `pearArtist`, `pearVideoId`, `pearUrl`, `pearDurationMs`: the song, when known.
- `pearReason`: `notallowed`, `notfound`, `blocked`, `explicit`, `unavailable`, `toolong`, `duplicate`, `limit` or `error`.

## Song Request Taken Back

- Kind: trigger
- Code: 99948
- Type: PearSongRequestTakenBack
- Category: Integrations/Pear Desktop
- Needs: Pear Desktop connected

Fires when a song request is taken back.

### When

Fires when a song request is taken back. This is a Streamerz extension.

### Fields

No settings. Enable the trigger on the action that should run.

### Arguments

- `pearRequester`: who asked. `pearTitle`, `pearArtist`, `pearVideoId`, `pearUrl`, `pearDurationMs`: the song, when known.

## Song Skipped

- Kind: trigger
- Code: 99949
- Type: PearSongSkipped
- Category: Integrations/Pear Desktop
- Needs: Pear Desktop connected

Fires when a song is skipped by a command or by a vote.

### When

Fires when a song is skipped by a command or by a vote. This is a Streamerz extension.

### Fields

No settings. Enable the trigger on the action that should run.

### Arguments

- `pearRequester`: who asked. `pearTitle`, `pearArtist`, `pearVideoId`, `pearUrl`, `pearDurationMs`: the song, when known.
- `pearReason`: `command` or `vote`.

## Vote Skip

- Kind: trigger
- Code: 99950
- Type: PearVoteSkip
- Category: Integrations/Pear Desktop
- Needs: Pear Desktop connected

Fires when a viewer votes to skip the song.

### When

Fires when a viewer votes to skip the song. This is a Streamerz extension.

### Fields

No settings. Enable the trigger on the action that should run.

### Arguments

- `pearRequester`: who asked. `pearTitle`, `pearArtist`, `pearVideoId`, `pearUrl`, `pearDurationMs`: the song, when known.

## Song Blocked

- Kind: trigger
- Code: 99951
- Type: PearSongBlocked
- Category: Integrations/Pear Desktop
- Needs: Pear Desktop connected

Fires when a moderator blocks the song that plays: it is skipped and never taken again.

### When

Fires when a moderator blocks the song that plays: it is skipped and never taken again. This is a Streamerz extension.

### Fields

No settings. Enable the trigger on the action that should run.

### Arguments

- `pearRequester`: who asked. `pearTitle`, `pearArtist`, `pearVideoId`, `pearUrl`, `pearDurationMs`: the song, when known.

## Song Liked

- Kind: trigger
- Code: 99952
- Type: PearSongLiked
- Category: Integrations/Pear Desktop
- Needs: Pear Desktop connected

Fires when the song that plays is liked from chat.

### When

Fires when the song that plays is liked from chat. This is a Streamerz extension.

### Fields

No settings. Enable the trigger on the action that should run.

### Arguments

- `pearTitle`, `pearArtist`, `pearAlbum`, `pearVideoId`, `pearUrl`, `pearDurationMs`, `pearCover`: the song.

## Volume Changed

- Kind: trigger
- Code: 99953
- Type: PearVolumeChanged
- Category: Integrations/Pear Desktop
- Needs: Pear Desktop connected

Fires when Pear Desktop's volume changes.

### When

Fires when Pear Desktop's volume changes. This is a Streamerz extension.

### Fields

No settings. Enable the trigger on the action that should run.

### Arguments

- `pearValue`: the volume now.
- `pearPrevious`: the volume before.

## Repeat Changed

- Kind: trigger
- Code: 99954
- Type: PearRepeatChanged
- Category: Integrations/Pear Desktop
- Needs: Pear Desktop connected

Fires when Pear Desktop's repeat changes.

### When

Fires when Pear Desktop's repeat changes. This is a Streamerz extension.

### Fields

No settings. Enable the trigger on the action that should run.

### Arguments

- `pearValue`: `NONE`, `ALL` or `ONE`.
- `pearPrevious`: what it was.

## Shuffle Changed

- Kind: trigger
- Code: 99955
- Type: PearShuffleChanged
- Category: Integrations/Pear Desktop
- Needs: Pear Desktop connected

Fires when shuffle is turned on or off.

### When

Fires when shuffle is turned on or off. This is a Streamerz extension.

### Fields

No settings. Enable the trigger on the action that should run.

### Arguments

- `pearValue`: `true` or `false`.
- `pearPrevious`: what it was.

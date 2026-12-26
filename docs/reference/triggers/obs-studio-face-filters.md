# OBS Studio / Face Filters (triggers)

What a face on a camera in OBS does. They need the face filters add-on (Face filters page). Only the name of the camera
and which trigger it was reach Streamerz: no picture, no place of the face, no score, and nothing about who it is.

## Mouth Open

- Kind: trigger
- Code: 99774
- Type: ObsMouthOpen
- Category: OBS Studio/Face Filters
- Needs: an OBS connection on this computer (Stream Apps) and the face filters add-on in it (Face filters page)

Fires when the mouth opens wide.

### Fields

| Field | Key | What it holds |
| --- | --- | --- |
| Connection (empty: any) | `connectionId` | The id of the OBS connection. Empty: any connection. |
| Camera (empty: any with a look on) | `sourceName` | The camera's name in OBS. With a name, that camera is followed whenever it shows, also with no look on. Empty: only cameras with a look on. |

### Arguments

- `connectionId`: the OBS connection.
- `sourceName`: the camera.

### When

While the camera shows in OBS and the action is on. Each time once: it must end before it can fire again.

## Eyebrows Raised

- Kind: trigger
- Code: 99775
- Type: ObsBrowsRaised
- Category: OBS Studio/Face Filters
- Needs: an OBS connection on this computer (Stream Apps) and the face filters add-on in it (Face filters page)

Fires when the eyebrows go up.

### Fields

| Field | Key | What it holds |
| --- | --- | --- |
| Connection (empty: any) | `connectionId` | The id of the OBS connection. Empty: any connection. |
| Camera (empty: any with a look on) | `sourceName` | The camera's name in OBS. With a name, that camera is followed whenever it shows, also with no look on. Empty: only cameras with a look on. |

### Arguments

- `connectionId`: the OBS connection.
- `sourceName`: the camera.

### When

While the camera shows in OBS and the action is on. Each time once: it must end before it can fire again.

## Smile

- Kind: trigger
- Code: 99776
- Type: ObsSmile
- Category: OBS Studio/Face Filters
- Needs: an OBS connection on this computer (Stream Apps) and the face filters add-on in it (Face filters page)

Fires when a smile begins.

### Fields

| Field | Key | What it holds |
| --- | --- | --- |
| Connection (empty: any) | `connectionId` | The id of the OBS connection. Empty: any connection. |
| Camera (empty: any with a look on) | `sourceName` | The camera's name in OBS. With a name, that camera is followed whenever it shows, also with no look on. Empty: only cameras with a look on. |

### Arguments

- `connectionId`: the OBS connection.
- `sourceName`: the camera.

### When

While the camera shows in OBS and the action is on. Each time once: it must end before it can fire again.

## Blink

- Kind: trigger
- Code: 99777
- Type: ObsBlink
- Category: OBS Studio/Face Filters
- Needs: an OBS connection on this computer (Stream Apps) and the face filters add-on in it (Face filters page)

Fires when both eyes close.

### Fields

| Field | Key | What it holds |
| --- | --- | --- |
| Connection (empty: any) | `connectionId` | The id of the OBS connection. Empty: any connection. |
| Camera (empty: any with a look on) | `sourceName` | The camera's name in OBS. With a name, that camera is followed whenever it shows, also with no look on. Empty: only cameras with a look on. |

### Arguments

- `connectionId`: the OBS connection.
- `sourceName`: the camera.

### When

While the camera shows in OBS and the action is on. Each time once: it must end before it can fire again.

## Face Found

- Kind: trigger
- Code: 99778
- Type: ObsFaceFound
- Category: OBS Studio/Face Filters
- Needs: an OBS connection on this computer (Stream Apps) and the face filters add-on in it (Face filters page)

Fires when a face comes into a picture that had none.

### Fields

| Field | Key | What it holds |
| --- | --- | --- |
| Connection (empty: any) | `connectionId` | The id of the OBS connection. Empty: any connection. |
| Camera (empty: any with a look on) | `sourceName` | The camera's name in OBS. With a name, that camera is followed whenever it shows, also with no look on. Empty: only cameras with a look on. |

### Arguments

- `connectionId`: the OBS connection.
- `sourceName`: the camera.

### When

While the camera shows in OBS and the action is on. Each time once: it must end before it can fire again.

## Face Lost

- Kind: trigger
- Code: 99779
- Type: ObsFaceLost
- Category: OBS Studio/Face Filters
- Needs: an OBS connection on this computer (Stream Apps) and the face filters add-on in it (Face filters page)

Fires when the last face is gone for a moment. A hand in front of it for less than a third of a second does not count.

### Fields

| Field | Key | What it holds |
| --- | --- | --- |
| Connection (empty: any) | `connectionId` | The id of the OBS connection. Empty: any connection. |
| Camera (empty: any with a look on) | `sourceName` | The camera's name in OBS. With a name, that camera is followed whenever it shows, also with no look on. Empty: only cameras with a look on. |

### Arguments

- `connectionId`: the OBS connection.
- `sourceName`: the camera.

### When

While the camera shows in OBS and the action is on. Each time once: it must end before it can fire again.

## Wink Left

- Kind: trigger
- Code: 99791
- Type: ObsWinkLeft
- Category: OBS Studio/Face Filters
- Needs: an OBS connection on this computer (Stream Apps) and the face filters add-on in it (Face filters page)

Fires when only the person's left eye closes.

### Fields

| Field | Key | What it holds |
| --- | --- | --- |
| Connection (empty: any) | `connectionId` | The id of the OBS connection. Empty: any connection. |
| Camera (empty: any with a look on) | `sourceName` | The camera's name in OBS. With a name, that camera is followed whenever it shows, also with no look on. Empty: only cameras with a look on. |

### Arguments

- `connectionId`: the OBS connection.
- `sourceName`: the camera.

### When

While the camera shows in OBS and the action is on. Each time once: it must end before it can fire again.

## Wink Right

- Kind: trigger
- Code: 99792
- Type: ObsWinkRight
- Category: OBS Studio/Face Filters
- Needs: an OBS connection on this computer (Stream Apps) and the face filters add-on in it (Face filters page)

Fires when only the person's right eye closes.

### Fields

| Field | Key | What it holds |
| --- | --- | --- |
| Connection (empty: any) | `connectionId` | The id of the OBS connection. Empty: any connection. |
| Camera (empty: any with a look on) | `sourceName` | The camera's name in OBS. With a name, that camera is followed whenever it shows, also with no look on. Empty: only cameras with a look on. |

### Arguments

- `connectionId`: the OBS connection.
- `sourceName`: the camera.

### When

While the camera shows in OBS and the action is on. Each time once: it must end before it can fire again.

## Kiss

- Kind: trigger
- Code: 99793
- Type: ObsKiss
- Category: OBS Studio/Face Filters
- Needs: an OBS connection on this computer (Stream Apps) and the face filters add-on in it (Face filters page)

Fires when the lips make a kiss.

### Fields

| Field | Key | What it holds |
| --- | --- | --- |
| Connection (empty: any) | `connectionId` | The id of the OBS connection. Empty: any connection. |
| Camera (empty: any with a look on) | `sourceName` | The camera's name in OBS. With a name, that camera is followed whenever it shows, also with no look on. Empty: only cameras with a look on. |

### Arguments

- `connectionId`: the OBS connection.
- `sourceName`: the camera.

### When

While the camera shows in OBS and the action is on. Each time once: it must end before it can fire again.

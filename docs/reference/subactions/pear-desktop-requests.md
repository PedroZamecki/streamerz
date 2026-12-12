# Integrations / Pear Desktop / Song Requests (sub-actions)

These change the Pear Desktop song requests' group: the one the action is in, else the installed template's.

## Open or Close Song Requests

- Kind: sub-action
- Code: 99930
- Type: PearOpenorCloseSongRequests
- Category: Integrations/Pear Desktop/Song Requests
- Needs: the Pear Desktop song requests template

Opens or closes the song requests. This is a Streamerz extension.

### Fields

| Field | Key | What it holds |
| --- | --- | --- |
| State | `state` | Open, Close or Toggle. |

### Arguments

- `pearRequestsOpen`: `true` or `false`, as text.

## Clear Song Requests

- Kind: sub-action
- Code: 99931
- Type: PearClearSongRequests
- Category: Integrations/Pear Desktop/Song Requests
- Needs: nothing

Forgets the song requests waiting. The songs stay in Pear Desktop's queue. This is a Streamerz extension.

### Fields

No settings. Uses the connected Pear Desktop.

### Arguments

- `pearOk`: `true`.

## Change Request Rule

- Kind: sub-action
- Code: 99932
- Type: PearChangeRequestRule
- Category: Integrations/Pear Desktop/Song Requests
- Needs: the Pear Desktop song requests template

Changes one rule of the song requests. This is a Streamerz extension.

### Fields

| Field | Key | What it holds |
| --- | --- | --- |
| Rule | `rule` | Who may ask, songs per viewer, per subscriber, roles with no limit, longest song, block explicit, who may ask for explicit songs, who may skip, skip own, votes to skip, skip cooldown, who controls the player, or where requests go. |
| Value | `value` | The new value. Variables are expanded. |

### Arguments

- `pearRule`: the rule's key.
- `pearRuleValue`: the value it has now.

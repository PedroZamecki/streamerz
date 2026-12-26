# Core / Overlays (triggers)

Triggers for overlays. See [Overlays](../../OVERLAYS.md). Streamerz only: Streamer.bot does not have them.

## Overlay Control Changed

- Kind: trigger
- Code: 99881
- Type: OverlayControlChanged
- Category: Core/Overlays
- Needs: an overlay with live controls (`meta.template.controls`)

Fires when a live control of an overlay is set: from its Live tab, its dock, an action, one of its pages or an assistant.

### Fields

| Field | Key | What it holds |
| --- | --- | --- |
| Overlay | `overlay` | Only this overlay (empty: any). |
| Control | `control` | Only this control (empty: any). |

### Arguments

- `overlay`: the overlay's name.
- `control`: the control's name.
- `value`: what it holds now (a button: when it was pressed, in milliseconds since 1970).
- `old`: what it held before (empty for a button).
- `from`: who set it: `window`, `dock`, `action`, `page` or `mcp`.
- Plus `triggerId`, `triggerName`, `triggerCategory` and `eventSource`.

### When

Each time a control is set, even to the value it had.

### Notes

- Set Overlay Control in an action this trigger runs doesn't fire it again.

## Floating Chat Changed

- Kind: trigger
- Code: 99882
- Type: FloatingChatChanged
- Category: Core/Overlays

### When

Fires when the window, tray, shortcut or a request changes visibility, lock or look.
An action can change these without starting another action.

### Fields

None.

### Arguments

- `floatingChatVisible` tells whether the user has turned floating chat on.
- `floatingChatLocked` tells whether clicks pass through.
- `floatingChatLook` is default, compact or bubble.

## Floating Window Changed

- Kind: trigger
- Code: 99886
- Type: FloatingWindowChanged
- Category: Core/Overlays

### When

Fires when a floating window's settings change on its page, from its own bar, a shortcut or a request.
An action can change these without starting another action.

### Fields

| Field | Key | What it holds |
| --- | --- | --- |
| Name | `window` | The window's name or id. Empty means any. |

### Arguments

- `floatingWindowId` is the window's id. The original chat's is `chat`.
- `floatingWindowName` is its name.
- `floatingWindowVisible` tells whether it is on.
- `floatingWindowLocked` tells whether clicks pass through.
- `floatingWindowContent` is chat, events, text, web or overlay.

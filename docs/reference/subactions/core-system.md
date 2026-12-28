# Core / System (sub-actions)

Sub-actions that run programs and press keys on the computer, and show notifications.

## Run a Program

- Kind: sub-action
- Code: 6
- Type: RunExecutable
- Category: Core/System
- Needs: nothing

Runs a program with arguments.

### Fields

| Field | Key | What it holds |
| --- | --- | --- |
| Command | `command` | The program to run. |
| Arguments | `arguments` | The arguments. On Linux, spaces separate them and double quotes group words. |
| Working directory | `workingDir` | The folder to run in. Empty uses the folder of the program. |
| Wait for exit (s) | `waitForExit` | How many seconds to wait for the program to end. 0 runs it and moves on. |
| Environment (NAME=value) | `envVars` | Extra environment variables for the program. |

### Arguments

- The program gets the arguments of the action as JSON on its standard input.
- With Wait for exit above 0, the program's output is read after it ends:
  - `outputCount`: the number of output lines.
  - `output0`, `output1`... : each output line.
  - A JSON object in the output adds its keys as arguments. Lines like `key=value` add their keys as arguments too.

### Notes

- On Linux the arguments are split as described above. On Windows the text is passed to the program as it is.
- With Wait for exit above 0, a program that doesn't end in time is logged as an error.

## Keyboard Press

- Kind: sub-action
- Code: 1012
- Type: KeyboardPress
- Category: Core/System
- Needs: nothing

Presses a key, with optional modifier keys.

### Fields

| Field | Key | What it holds |
| --- | --- | --- |
| Key | `key` | Click the keyboard button and press the combination, or use the list. Esc cancels recording. |
| Modifiers | `modifiers` | A number of flags added together: 1 Alt, 2 Control, 4 Shift, 8 Windows. |

### Arguments

None set.

### Notes

- On Windows, sends the key and modifiers through SendInput. The key must match a name from the hotkey list.
- On Linux, keyboard simulation is not implemented and the action logs a warning.

## Toast Notification

- Kind: sub-action
- Code: 1024
- Type: ToastNotification
- Category: Core/System
- Needs: nothing

Shows a desktop notification: a toast on Windows, the system's notification on Linux. Clicking it fires
Toast Activation.

### Fields

| Field | Key | What it holds |
| --- | --- | --- |
| Toast Id | `toastId` | An id for the toast, passed on to Toast Activation. |
| Title | `title` | The title. |
| Text | `text` | The text. |
| Attribution | `attribution` | Who it is from; empty: `Streamerz`. |
| Icon Path | `iconPath` | An image file shown with it; empty: Streamerz's icon. |

### Arguments

None set.

### Notes

- Variables in every field are filled in first.
- In dev mode (and in scenarios) nothing is shown: the log says what would have been.
- Windows shows it as from PowerShell's app id, as Streamerz's other notifications.

## Get Clipboard

- Kind: sub-action
- Code: 99789
- Type: ClipboardGet
- Category: Core/System
- Needs: on Linux, wl-clipboard (Wayland) or xclip or xsel (X11)

Reads the text on the system clipboard into a variable. This sub-action is Streamerz only: Streamer.bot does not have it, and skips it in an export.

### Fields

| Field | Key | What it holds |
| --- | --- | --- |
| Save the result in (variable name) | `variableName` | The name of the variable that gets the text. Empty: `clipboard`. |

### Arguments

- The variable named (default `clipboard`) holds the clipboard's text, empty when it has none.

## Set Clipboard

- Kind: sub-action
- Code: 99790
- Type: ClipboardSet
- Category: Core/System
- Needs: on Linux, wl-clipboard (Wayland) or xclip or xsel (X11)

Puts a text on the system clipboard, ready to paste. Variables, such as `%user%`, are filled in first. This sub-action is Streamerz only: Streamer.bot does not have it, and skips it in an export.

### Fields

| Field | Key | What it holds |
| --- | --- | --- |
| Text | `text` | What to copy. |

### Arguments

None.

### Notes

- It works while the window is hidden too: Streamerz asks the system, not its window.


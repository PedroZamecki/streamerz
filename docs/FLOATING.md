# Floating chat

In **Chat**, choose **Floating chat** next to Options and turn on **Show over other windows**.
New messages from the existing accounts now appear over the game. You can close the main
window to the tray. Quitting Streamerz ends both windows.

1. Choose a screen or leave Automatic on. Drag the chat to move it and drag an edge to resize.
   Use Center if you lose track of it.
2. Pick a look and text size. Compact fits more lines. Bubbles separate messages. Opacity
   affects the background so text stays readable. Turn on timestamps if you need them.
3. Choose the platforms and whether to show events, badges and avatars. Hide commands skips
   messages starting with `!` or `/`. Hide bots recognizes your configured bots and common
   bot names. Add any other names separated by commas. A change of filters clears old lines.
4. Set a lock shortcut if you want one. Press **Lock** on the floating window. Clicks now reach
   the game. After the last line fades the window is invisible. Unlock with the same shortcut,
   from the tray or in Chat. The tray can also show or hide chat.

Use a windowed or borderless game. An exclusive fullscreen game can cover chat. Streamerz
never loads code into the game. Test with a recording before going live.

- Windows can ask supported capture tools to leave the chat out. Check your preview.
- Linux cannot guarantee this. Capture the game window instead of the screen. Wayland uses
  the overlay layer where available. On GNOME it needs XWayland, where a native fullscreen
  window can cover it. On X11 without a compositor there are holes around the rows but no
  partial transparency inside them.
- Pictures use the same cache as Chat. Animated emotes show a still frame. With Memory Saver
  on, text substitutes for downloaded images. Chat keeps only recent lines that fit the window.
  Reopening starts with new messages.

To change a look for a reward, add **Floating Chat Look** to the action and pick a style.
See [Core / Overlays](reference/subactions/core-overlays.md) for the other actions and
[Floating Chat Changed](reference/triggers/core-overlays.md) for its arguments.
[The MCP tool](MCP.md#floating-chat) can also take a picture of just this window.

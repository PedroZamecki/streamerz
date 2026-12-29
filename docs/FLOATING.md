# Floating chat

In **Chat**, choose **Floating chat** next to Options and turn on **Show over other windows**.
Messages from the existing accounts now appear over the game, those of the last seconds too. You can close the main
window to the tray. Quitting Streamerz ends both windows.

1. Choose a screen or leave Automatic on. Drag the chat to move it and drag an edge to resize.
   Use Center if you lose track of it.
2. Press **Style** on the window to change how it looks, right there. See "Make it yours" below.
3. Choose the platforms and whether to show events, badges and avatars. Hide commands skips
   messages starting with `!` or `/`. Hide bots recognizes your configured bots and common
   bot names. Add any other names separated by commas. The lines on the screen follow at once.
4. Press **Lock** on the floating window, or Ctrl+Shift+F9. To change it, open **Screen and size** and click the
   keyboard button beside **Lock shortcut**. Press the combination, then save. Esc cancels recording.
   Use the list to pick a key by hand or the eraser to turn the shortcut off. Clicks now reach
   the game. Once the last line fades there is no window at all. Unlock with the same shortcut,
   from the tray or in Chat. The tray can also show or hide chat.

Use a windowed or borderless game. An exclusive fullscreen game can cover chat. Streamerz
never loads code into the game. Test with a recording before going live.

- Windows can ask supported capture tools to leave the chat out. Check your preview.
- Linux cannot guarantee this. Capture the game window instead of the screen. Wayland uses
  the overlay layer where available (KDE, Hyprland, Sway and others). GNOME has none: chat goes
  through XWayland there, a fullscreen window can cover it, and nobody has tried it yet. On X11 without a
  compositor there are holes around the rows but no partial transparency inside them.
- Lines look like the ones on the Chat page: the same badges, emotes (moving ones move), mentions,
  replies and events. Pictures use the same cache. If you turned moving emotes off for Chat, they
  stay still here too. With Memory Saver on, text takes the place of downloaded pictures.
- While it is unlocked and empty, four lines show how it will look.

## Make it yours

While the window is unlocked, it works like a page in Word: press what you want to change and its tools show up at the
top. Everything changes as you go, over your real chat, and is saved when you let go.

- **Start from a look.** The list shows each one drawn: Plain, Compact, Bubbles, Columns, Name on top, Cards, Nineties
  windows, Modern windows, Terminal and Outlined letters. Each is only a start: change anything in it.
- **Press a name, a message, an alert, a reply, the time, a badge or the box.** You get its font, size, bold, italic,
  underline, capitals, colour, highlight, side and outline. Names can keep each person's colour.
- **Two columns.** Choose it in **Where the name is** and drag the dashed line between them: the name at 30% on the
  right, the message on the left in the rest, or any other way.
- **Boxes.** Border, corners, background, space and a window around each message, with the name in its title.
- **Any order.** The arrows move the time, platform, picture, badges and name past each other. The eye hides one.
- Pull a number sideways, turn the wheel over it or use its plus and minus.
- Undo, redo and going back to the look as it was are beside the look.
- **Try it with new messages.** The button with a plus sends a made-up one, different each time: a short one, a long one,
  a reply, a gift, a follow. The play button sends one after another until you press it again. Only that window
  shows them. **Test message** on the Floating page sends your own words, name, platform, role or event.

The tools fill the width of the window, whatever it is. A wide one shows them in one or two lines, with words beside the
icons.

A small window borrows room for the tools and goes back to its size after. **Lock** puts them away. The same is on the
**Floating** page, with the palette button of each chat, alerts or text window.

## Links

The first two links to a Twitch clip or video, YouTube, Spotify, a Kick clip, TikTok or SoundCloud in a message show a
card with its picture, title and who made it. Turn it off for a window with the link button in **Style**. Which sites
to show is in **Chat > Options > Link previews**. Pictures keep their place while they load, so nothing jumps.

## For a reward

To change a look for a reward, add **Floating Chat Look** to the action and pick a style.
See [Core / Overlays](reference/subactions/core-overlays.md) for the other actions and
[Floating Chat Changed](reference/triggers/core-overlays.md) for its arguments.
[The MCP tool](MCP.md#floating-chat) does all of this too: an assistant can style the window, send test messages, take a
picture of just this window and undo.

## Windows of your own

**Floating**, under Automation, has a window for anything else you want over the game. Press **New window**, name it and
pick what it shows. Any name will do; a second "Chat" becomes "Chat 2". Actions remember the window itself, so you can
rename it later.

- **Chat** or **Alerts**, with their own platforms, people, words and look. Tick only gifts for a gift window.
- **Text** of yours. `~goal~` shows a saved global and follows it.
- **Web page**: any address, with its zoom, your own CSS and a script. It starts signed out and forgets everything when
  it closes. It has no camera, microphone or way into Streamerz.
- **Streamerz overlay**: one of your overlays. Streamerz turns its HTTP server on for it.

Unlocked, a page works as in a browser: click, scroll and type in it. Its bar moves it and its edges resize it. Press
**Lock** and the clicks and keys go to the game. The page stays where it was, without the bar above it; at the top of
the screen it goes up to the edge. Unlock it on the Floating page, or with a shortcut of its own.

While you change a window, it stays beside the form and shows each change at once. It leaves the question alone too when
you delete it. It goes to the other side when the
mouse comes near. Cancel puts everything back.

### A see-through chat of Twitch, YouTube or Kick

Paste the address of the pop-out chat. The address of a Twitch or Kick channel, or of a YouTube video, works too: **Open
channel chat** takes you to its chat.

- **Transparent background** takes away what the page paints behind its text, also what it adds later, and asks for its
  dark look. Dark words on nothing become light, with a shadow. Cards, badges and pictures keep their colors.
- **Only the messages** hides the header, the leaderboards, the banners and the box to write in while the window is
  locked. Unlock it and they are back.
- **CSS** of yours wins over all of this, and over the page.

Web pages and overlays use the web engine of the system: WebKitGTK 4.1 on Linux, WebView2 on Windows. Streamerz says
so when it is missing. Its processes exist only while such a window is open. On Linux, sound and video in a page also need
GStreamer's good plugins. Without them the page runs with neither. Unmute the window and its row says which package to install.
Actions can control any window by name with
[Control Floating Window](reference/subactions/core-overlays.md).

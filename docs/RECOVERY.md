# Recovery

Anything can stop at any moment: the internet, a platform, OBS, an AI agent, a cable, the disk, Streamerz
itself. A streamer is live and looking elsewhere, so Streamerz gets back to work by itself, as if nothing
happened, and only asks when a person is really needed.

## The rules

Each new feature, fix and review is held to these.

1. **Say which kind of failure it is.** One that passes (no network, a busy server, a usage limit, a program
   that is closed) is tried again. One that needs a person (a login refused, a permission denied, no space)
   says so once, with what to do, and isn't tried in a loop.
2. **Nothing gives up silently.** A task that ends because something failed starts again, or shows an error that
   stays until it is fixed. "Until Streamerz restarts" is a bug.
3. **Wait longer each time.** Use `http::reconnect_delay`. Tell of a failure the first time, not at each try, and
   take the error away by itself once it works.
4. **Every wait has an end.** Connecting, a request, a child program, a lock on something outside. An open
   connection needs a way to notice that the other side is gone (its own pings, or `listen::keep_alive`).
5. **Work a person would miss is on disk** before it matters, written whole or not at all (`fileio::replace`,
   `Saver`), and comes back after a crash. A damaged file is kept aside, never written over.
6. **Never do a thing twice.** When the answer to an action was lost, find out what happened before doing it
   again. What can't be asked isn't repeated: say that it may have happened.
7. **Catch up on what was missed** when the other side can tell (chat history, followers, events with an id),
   without telling anything twice.
8. **Any order of starting works.** OBS after Streamerz, the network after both, a device plugged in later.
9. **What a person chose stays.** Something they stopped or turned off doesn't come back by itself.
10. **Waiting costs nothing.** Wait for a word from the system or the other side. Only when there is none, look now
    and then, and only while something needs it.
11. **Each way of failing has a test** that breaks it and sees it come back. A new part gets a line in the
    table below.

`core/boundary.rs` fails the tests when code opens a port, takes a connection, opens a WebSocket, watches a
folder or writes a file without the shared parts that recover.

### Ask of every change

What happens when this drops halfway? When it never answers? When it says no? When Streamerz crashes right
here? When the disk is full? When the computer sleeps for an hour? When it starts with no internet? When it
happens twice?

## Every part, and how it comes back

| Part | What goes wrong | What happens |
|---|---|---|
| Overlay startup | the feed, a drawing, a font or a picture fails or stalls | failed assets release their wait, the page shows what it has after four seconds and the feed keeps reconnecting |
| Twitch, YouTube, Kick, TikTok | the connection drops or goes quiet, no network at start | connects again with growing waits; chat history fills the gap where the platform has it |
| Chat link previews | a site is slow, offline or refuses the item | Keep the site and address in place. Retry temporary failures twice with growing waits. Leave private or missing items alone. Turning previews off cancels pending lookups. |
| Twitch events | asking for one fails: no answer, "slow down", a problem at Twitch | told once and asked again with growing waits while the session lasts; the bot's session is opened again |
| Twitch follows | follows while it was disconnected | read from the follower list after connecting again, up to an hour back, each told once |
| Kick through the relay | the relay or the connection drops | goes on after the last event it got |
| YouTube with several lives | the chat drops | goes on with the live that was picked, without asking again |
| Login | expired, or refused by the platform | renewed by itself; if refused, one notice asks to sign in |
| Streamerz account | no network at start | tried again until there is one |
| OBS add-ons | replacement fails or OBS is still running | Keep the old binary outside plugins. Restore a moved DLL if publication fails. OBS uses the old build until restart. |
| OBS, Streamlabs Desktop | closed, restarted, its computer off or asleep | connects again when it is back; a computer gone without a word is noticed within about a minute |
| | OBS answers "not ready", because it is still loading | what is on is read again until OBS answers, with growing waits, for as long as it stays connected |
| OBS outputs (Aitum, Vertical, any plugin) | one starts, stops or loses its server while the page is open, by Streamerz or in OBS | OBS's own event brings one new read, so the page follows in under a second. Without the OBS module, an extra output that is reconnecting has no event and shows at the next read |
| | OBS doesn't say what is on | the page says unknown, never stopped |
| | one doesn't stop, or its answer is lost | Stop all goes on with the others, the main stream last, and waits up to 10 seconds for what OBS says, not for the answer. The ones that didn't stop are named, with Retry. The stop is sent once |
| OBS during a stream | it falls behind while the Stream page or the overlay editor shows a picture | the picture slows down in steps, then pauses, and the page says so. It speeds up again once OBS kept up, waiting longer each time that was too soon |
| OBS's picture on the Stream page | OBS closes, or crashes with a view open | the view ends within seconds and another opens when OBS is back. The shared memory has no name once opened, so nothing is left behind |
| | the graphics card can't show OBS's textures | the view goes through memory instead, and if that can't be read either, screenshots |
| | the desktop doesn't take OBS's textures, or knows no surfaces under a window | the window draws them itself, and if it can't either, the view goes through memory |
| | the window is hidden, on another workspace or covered | the desktop asks for no more pictures, so none is asked of OBS. The next one comes when it is seen again |
| | OBS never sends the textures | the socket is ours and is only read, never waited for: the view opens again through memory |
| animated emotes, the overlay editor's preview | something covers them, the desktop holds every buffer, or won't make their surface | the window draws them itself, and they go back over it once they can. The newest picture is shown when a buffer is free |
| a shared chat's channel picture | the lookup fails or the picture doesn't download | a people icon stands in its place, and it is asked for again with a later message |
| sound levels on the Stream page | OBS closes, or lets the shared memory go | they stand still for three seconds, then are asked for again. Without the module, or when it can't be opened, they come through the connection |
| a transition for the vertical canvas | Aitum Vertical isn't there, is live, or refuses it | OBS's own transition is set all the same, and the vertical one says why. "Use there too" does only what's missing |
| `overlay_art` (pictures and fonts from the internet) | the site drops, refuses or sends half a file | it says so and nothing is added: a file goes in whole with its credit or not at all. Asking again starts anew, and a page never waits for the site while live |
| an alert of a set (`examples/kit`) | its animation never ends, or its picture is missing | the next one comes after 20 seconds at most, and the log says why |
| an overlay page made a film (Make OBS lighter) | Streamerz or OBS ends halfway, or OBS refuses a step | what is done is on disk before OBS hears of it: a swap that fails is put back at once, or later with "Put it back". A film that was never finished is deleted |
| | its overlay changes | OBS shows the older look, and the Stream page says so with a button that makes it again |
| the OBS module, in a development build | a build stops halfway, or is still being written | it is taken once nothing changed for 3 seconds, checked after it is copied, and put in place in one step. The one before stays as a backup |
| face filters: try it on | the camera disappears, OBS closes or no picture arrives for two seconds | discard the picture and show how to try again. Only the window can start another preview. OBS releases the copy after two seconds if the window crashes |
| face effects | invalid design, hidden camera, lost reply or OBS restart | A refused change leaves the old look intact. The module clock ends each effect. Never replay on reconnect. |
| face filters: designs imported in OBS | a file is missing or damaged, OBS crashes in the middle of an import, or its answer is lost | the gallery names the damaged one and what is wrong, and the others work. An import appears whole or not at all, and the next one clears what was left. OBS says when the list changes, and the pickers read it again on the next connection |
| face filters: what is on | OBS closes, crashes or changes collections | OBS loads lasting looks from its own collection. Streamerz discards its page snapshot and renews action subscriptions only. Timed looks never replay. |
| | the connection drops, and OBS stays | OBS goes on by itself. Streamerz asks what is on before it says anything, so nothing is put on twice |
| | an answer is lost | nothing is sent again by itself. The page asks for what is on |
| | Streamerz closes or crashes | what is on stays, and what has a time ends in OBS. The page reads it when it opens |
| face filters: in OBS | the camera is hidden, off, or changes its size | the thread ends and its memory goes back, and starts anew when the camera shows |
| | the tracker is slow or the computer busy | OBS waits a third of a picture at most, 10 ms at the longest. When that keeps missing, the picture is shown one later, within the limit, or the look follows a moment late. An answer older than 0.3 seconds is dropped |
| | the tracker or the graphics card fails, or the card is reset | the camera shows as it is, and it is tried again after 1 second, then 2, up to a minute. The page says so |
| | a look or a picture is wrong or gone | a wrong one is refused with the reason and what was on stays. A picture source that goes away takes only itself off |
| | the times of the camera's pictures jump or go back | what was known is dropped and it starts anew at the next picture |
| face filters: taken off | OBS is drawing that very camera, or the look comes back at once | the filter is taken off between two pictures, and lets go of the microphone right away, so the next one can hold it. `dev/face-sync.py --shake` does it hundreds of times in a whole OBS |
| face filters: the sound that waits | the microphone is taken out of OBS | the look goes on. Streamerz picks the next microphone and tells the add-on |
| | OBS crashes while the sound waits | OBS loads the filter of the add-on from the scene collection. It lets the sound through as it is, and takes itself off |
| | the look goes, or the camera is hidden | the sound stays held back for a minute, so that it doesn't jump at each look, and goes back in 20 ms with no click |
| a camera that stays behind | OBS keeps old pictures after a hiccup | Check says how long, Catch up drops them. By itself when that is turned on |
| | Streamerz closes while it checks | the add-on stops counting by itself, and nothing was changed |
| a camera kept at full speed | the driver forgets it, or another camera is there | set again when OBS connects, only on the device that was agreed to, and read back. Another one is left alone, and it is said once |
| | the driver refuses or never answers | 3 seconds at most, and it says so. It isn't tried in a loop |
| face filters: make your own | OBS closes or crashes, or is too slow to answer | the look being made stays open with what is wrong above its settings, and once OBS is back that goes away, the picture is drawn again and Save works. A look that can't be copied (an older add-on) leaves the start of a new one, with the reason. A saved look is replaced only after OBS drew the new one |
| | Streamerz crashes, or closes with a look not saved | every change is on disk. The page offers to go on with it, and what nobody goes on with is swept away an hour later, when another is made |
| | a shared file is damaged, made by a newer Streamerz, or names files outside of it | it says which, and nothing of it is kept |
| | the file is not one it can read, or is too large | it says why and what to do, and what was there stays |
| face filters: the add-on | the reviewed place changes, the signature is wrong or the disk is full | nothing is put in place, and the page says what to do. The earlier file is kept as a backup |
| a look of your own | the disk is full or Streamerz closes halfway | it is written whole or not at all. A file that isn't right is refused when it is put on, and stays as it is |
| a film the OBS module plays | its file is missing, cut short or damaged | the last picture stays, and the file is tried again after 2 seconds, then 4, up to a minute |
| Own servers (WebSocket, HTTP, UDP, Stream Deck, custom) | another program holds the port | shown as an error, taken as soon as it is free, the error goes away |
| Browser extension | startup, opening the socket or waiting for hello stalls | the extension drops the attempt after 12 seconds and retries with growing waits. Streamerz logs missing hellos, close codes, timeouts and connection errors |
| Browser diagnostics | the extension is older or the link drops | Use the ordinary request results. Each connection agrees on diagnostics again. Never wait for an event, replay it or retry a post because of it. Ignore unknown event codes. |
| OBS module diagnostics | the module is missing, a call times out or a request is refused | Record the result without the request payload. Limit repeated results and show the next change immediately. Logging makes no requests. The OBS log identifies the loaded build or the first registration failure. |
| TikTok sending | the extension goes away during a live | after 5 seconds, immediately for a queued message, ask the selected Chromium profile to start without a window once, and never twice in 10 minutes however often the link comes and goes. If the extension is still missing after its alarm, notify once and show what to do in Accounts until it reconnects. Firefox or an ambiguous installation needs the streamer to open the browser. With the switch in Accounts > TikTok > settings off, nothing is started and the warning stays |
| | TikTok stops answering its page in the browser (an empty answer, a page of HTML, requests that fail) while the page looks fine | the message is looked for in the live. When it isn't there, the page is replaced and the message goes once more from the new one, with a key of its own. With an empty answer and no other way reading the live nobody can look, so it isn't sent again and the person is told. A page that didn't help is replaced again after 1 minute, then 5, then 10. When a new page is turned away too, Accounts and one notification say to look at tiktok.com in that browser, until a message goes through. An extension that can't close its page within 10 seconds is asked to connect again |
| Saved TikTok title | the live starts before the signed-in browser is ready | wait for both the same room and its owner, even after a reconnect. Clear the saved title on success. When TikTok says no, try 6 times, 10 seconds apart. Never repeat a post whose reply was lost during this live |
| Shortcut recording | Cancel, focus loss, window closes or crashes | Streamerz lets its own shortcuts go while it records. They come back once the recorded key is let go, or when the recording is cancelled, the window loses focus or its process ends, with any change made meanwhile |
| Hotkeys | Hyprland loads its settings again, the desktop's portal restarts | given to the desktop again |
| Hotkeys | on Windows another program holds the combination, or Windows keeps it (F12) | the keyboard itself is listened to besides Windows' own shortcuts, and each press counts once. The log names the shared ones |
| | Windows refuses the listener | tried again with growing waits, told once |
| Hotkeys | the keyboard or its layout changes | on X11 the keys that print each sign are taken anew at once. Where the devices are read, the layout is asked again within 10 seconds of a press. A desktop that doesn't answer in half a second leaves what was known |
| Allow button of Key Press and Mouse Click (Wayland) | the password window is closed, or there is none to ask with | nothing changes, the form says so and the button stays; without polkit it asks in a terminal |
| MIDI | plugged in later, or unplugged and back | listened to |
| Sound devices | the sound server restarts | followed again |
| Voices, sound devices and what plays, on Windows | the thread that asked Windows first ends | nothing is taken away: `com::start` keeps it for the whole program |
| File watchers, file tails, overlay folders, the desktop's theme | the folder goes away (a drive, a network folder) or isn't there yet | watched again when it is back; a tail reads the lines it missed |
| Requests to a platform (chat, titles, moderation) | the network is gone for a moment | connects again within 2 seconds, before anything was sent |
| A connection kept for the next read | the other side closed it, or the network changed meanwhile | asked again over a new one, after 5 seconds without a word at most. What does something (a message, a title) always gets a connection of its own and is never sent twice |
| A gzipped answer | it is cut short, damaged, or over 16 MB once unzipped | the request failed, as with any other error: whoever asked never gets half an answer, and tries again as it always does |
| Chat on Twitch and Kick | "slow down" | sent again after the wait they ask for, up to 5 seconds |
| Chat on Kick | a reply is refused (400 or 404: what it answers may be deleted) | nothing was posted, so it goes once more as a message of its own. Any other refusal is told with all Kick says |
| Log | the disk is full or the file can't be written | the app goes on without those lines, and writes the next ones once there is room |
| | a run ends in a crash | its lines are on disk already. The next start keeps the file as an earlier run, 30 of them |
| | the same line comes again and again | written now and then, with how many were left out |
| | the file to send can't be written | the page says why. Nothing is left half written |
| Chat, on every platform | a message fails | an ERROR in the log with what the platform answered, how long the message was, who sent it, how many failed in a row and when the last one went. Never what it said. The first one that goes through again is logged too |
| Chat on TikTok | the browser or its page is gone for a moment | waits its turn for up to 90 seconds; one whose answer was lost is looked for in the chat first |
| Song requests | Streamerz or the player closes | the queue is on disk and goes on within 6 hours |
| An assistant that waits for chat (`wait_for`) | it takes long to come back, chat floods, Streamerz restarts | what was said is kept for 10 minutes and 500 messages. It is told how many it missed, or that it starts again from now. Nothing listens once nobody comes back |
| Countdowns | Streamerz closes or crashes | go on with the time that was left |
| Downloads | cut halfway | go on from where they stopped, and are checked before use |
| Settings | a crash while saving, a damaged file, a full disk | the last good copy is used and the damaged one kept aside; saving is tried again until it works |
| Community, chats with the assistant, the song queue | the same | a crash leaves the old file whole; a damaged one is kept aside and it starts anew |
| Floating chat | the renderer exits, the display server closes, its queue fills or its pipe stops accepting data | unsubscribe, end that child and start a new one with the saved settings and the lines still worth their seconds, those said meanwhile too, after a growing wait. Clear the warning when it answers. Hiding cancels the wait |
| | it ends while it draws a picture, a letter or a message | the log says why it ended (the panic, the failed Windows call or the exit code) and what it was drawing. That picture or letter is left out, or that message isn't sent again, so the new window stays. If it ends without a word, the next one says each step first; if that says nothing either, its messages are dropped |
| | Windows doesn't take its picture (a screen that changes, a locked computer) | the window stays and gives all of it again each second, and the log says since when and when it is back. After 15 seconds a new window is opened |
| | the child never starts or a picture never arrives | allow 8 seconds to start and 4 seconds for a picture, then restart. A request ends within 5 seconds |
| | Windows refuses capture exclusion, or Wayland has neither layer-shell nor XWayland | keep chat closed and explain how to enable it. Wait for a setting change |
| A web page over the game | it doesn't load, its process ends or it stops answering | its window tries again by itself after 1 second, then 2, up to 64. Told from the second time on, and the error goes away once it loads |
| | it uses too much memory (512 MB) | the page is closed and told once. Reload on the Floating page opens it again |
| | the system has no web engine | the window stays closed and says what to install. Wait for a setting change or Reload |
| | the system can't play sound or video (GStreamer has no `autoaudiosink`) | pages run without either, which would otherwise freeze them. An unmuted window names the package in its row. The log says it once when sound is wanted |
| | the page paints or adds a backdrop after it loaded | what came is looked at once, when the page says that it changed. No timer |
| | Streamerz or the window's program ends | the engine's processes end with it (30 ms) |
| Floating chat | the screen goes away or gets smaller | fit on the available screen. Keep the saved choice so it can return. On X11 switch to shaped rows while the compositor is down |
| | another window that is always on top covers it | it goes back above when the system says so (X11, Windows). Wayland's overlay layer is above anyway |
| | the computer sleeps or the clock changes | expire old lines by wall time on wake. On Linux the expiry alarm includes time asleep. Windows sends a power event |
| | a picture is late, missing, damaged or too large | keep its place, as wide as the picture will be, and draw it when Chat's shared cache has it. Its name takes the place once Chat gave the picture up |
| | the renderer ends while its look is being changed | every change is saved when the button is let go, so it opens again with all of them. Only the undo steps are lost |
| The window | it crashes | opens again by itself, twice a minute at most; everything else keeps running |
| | on Windows, the graphics driver restarts while nothing is drawn | noticed within a second, and every window is drawn again with the new one |
| Streamerz | it crashes, or a driver or library faults inside it | starts itself again at once and says so, hidden if its window was; after 3 crashes in 10 minutes it stays closed |
| Updates | a download fails, a new version doesn't start | the old version stays and it is tried later |
| Relay (`streamerz-relay`) | it crashes, or one request does | started again by the system without a limit; events are on disk and one bad request doesn't stop the rest |
| D-Bus (tray, shortcuts, notifications, keyring) | a message with a header field or a flag newer than Streamerz | what isn't known is ignored and the connection goes on (`patches/zbus`) |

### Ask AI

| What goes wrong | What happens |
|---|---|
| The connection drops, or the provider is busy or down | goes on by itself after 3, 10, 30, 60, 120 and then every 300 seconds, up to 26 times in a row |
| A usage limit | waits until it ends and goes on by itself. When the agent doesn't say the time: after 15, 30, then every 60 minutes. Another model or agent goes on at once |
| A limit that ends in more than a day, or a chat that went on by itself 24 times | waits for the person, with a **Continue** button |
| The agent says nothing for 5 minutes (15 for agents that report less) | stopped and started again where it was. A tool at work gets 20 minutes, and a question to the person any time |
| The agent crashes | started again where it was |
| Its own memory of the chat is lost | gets what was said from Streamerz |
| Streamerz closes or crashes | chats are on disk. One cut off less than 15 minutes ago goes on by itself, twice at most |
| Not signed in, not installed, no credit | says so once, with what to do. Messages in line are held until then |
| Streamerz crashes with messages in line, files attached or words typed | all of them are on disk. Each message in line is sent once |
| It crashes while the agent waits for an answer or a permission | the request goes on and asks again. Nothing is taken as a yes |
| It crashes in the middle of its changes | the list of what it changed, and how to undo it, is saved as it works |
| An attached file was moved or deleted | pictures and texts are copied when attached. For a sound or a video the agent is told the path, and says it isn't there |
| Ask AI in an action gets no answer (no connection, too slow, not an answer) | the action stops there and says so once. The chat it was about is new again, so the next run has it. Nobody gets points twice |
| An AI service has a problem of its own, isn't running or can't be reached | the action stops there and says so once. The next question asks it again |
| An AI service asks for a pause (429) | it is left alone for as long as it says, a minute when it doesn't say |
| An AI service refuses the key, or the account has no credit | it is left alone for 5 minutes and then twice as long up to an hour, and the row says what to do. A new key or **Test** asks at once |
| An AI service reached its limit of the hour or the day | it says so once and answers again in the next hour or day. The count is on disk (`ai-use.json`), so starting again doesn't start it over. A damaged file is kept as `ai-use.json.damaged` |
| Streamerz closes while Chat Gathered holds messages | they aren't answered later: an answer that late helps nobody |
| Ask AI in an action meets a usage limit or a missing sign-in | the agent is left alone until the limit ends, or for 5 minutes and then twice as long up to an hour. Running the action by hand asks at once |
| Streamerz closes or crashes while an action asks | the agent ends with it. The chat of those minutes is not judged, and points already given are on disk |

The agent is told which of its calls finished and which may have, so it looks before it does one again.
**Stop** ends the wait too. When a limit ends in the middle of a stream that started after you asked, it goes on
once the stream is over, so nothing changes under you.

## What can't come back

- **Killed by the system** (out of memory, `kill -9`, the power): nothing runs after that, so nothing can start
  Streamerz again. On Linux a desktop that starts it as a service can. The next start restores everything on disk.
- **Subs, cheers and raids on Twitch while disconnected**: Twitch doesn't send them again and has no list of them.
- **A poll in chat at the moment of a crash**: the votes are in memory only.
- **An action halfway through at a crash**: it isn't run again, since some of it already happened.

# Ask AI

A chat beside any page with an AI agent that is already installed on your computer. It can explain what is
on screen, and build or change things: a whole look, alerts, commands, scenes in OBS. It is off until you
turn it on in **AI & MCP**, and while off nothing of it runs.

Streamerz has no AI service of its own and needs no key: it starts the agent you use (Claude Code, Codex,
OpenCode, Gemini CLI or any that speaks the Agent Client Protocol) with the login that agent already has.

## Agent and model

Click the model below the message box. The list opens above it: your agents down the left, the models of the
one you chose, and how hard the model in use thinks at the right. Each model shows its exact version (Opus 5.6, not only
Opus), also when it is the agent's default. Older versions are under **Show more**. The star keeps a model
under your favourites, search looks through every agent, and Ctrl+1 to Ctrl+9 pick from the list.

The pick stays for new chats. Changing the agent in the middle of a chat keeps the chat: the new one reads
what was said. The models listed are the agent's own. Agents that keep no list on disk are asked for it the
first time you open them, which takes a few seconds.

## Asking

- **Name your own things** with `@`: type it and pick an action, command, timer, queue, overlay, or an OBS scene or source. The agent gets exactly
  that one, not a guess from its name.
- **Attach** pictures, texts, sounds and videos with the paperclip, by dropping them on the chat, or by pasting a
  screenshot. Up to 10 files of 20 MB for each message. The agent sees the pictures and reads the texts. Of a sound
  or a video it gets only the path, to use in an overlay or an action.
- **Keep typing while it works**. Enter puts the message in line, and it goes out when the work ends. Ctrl+Enter
  sends it into the work right away, for when the agent is going the wrong way. The line can be changed or emptied.
- **Go back** with **Edit and resend** on one of your messages: what came after it is forgotten, and what
  changed in your setup stays. The up arrow in an empty box brings back what you sent before.
- Select words in an answer and choose **Ask about this** to quote them.
- What you typed and didn't send stays in its chat, also after Streamerz closes.

When something is yours to decide (a colour, which platforms), the agent asks with buttons to pick from and room for
your own words, and waits.

## Permissions

Each chat has one of four, and Settings has the one new chats start with:

| Permission | Its own changes to Streamerz | Deleting, OBS, your stream |
| --- | --- | --- |
| Plan first | Doesn't change anything: says what it would do | The same |
| Confirm changes | Asks | Asks |
| Apply directly | Runs, and each change can be undone | Asks |
| Full access | Runs | Runs |

A plan ends with **Do it** and **Change the plan**. Doing it goes back to the permission the chat had before.

**Always allow in this chat** on a question allows that same operation for the rest of the chat. Reading
never asks. Instead of only refusing, you can write what to do instead. Passwords, raw OBS requests and the like stay out of reach with every permission.

Only the Streamerz window can allow something or give full access. A program connected through MCP can't
answer for you.

## While it works

The last line of the chat says what the agent does right now (thinking, writing, preparing a call, using a
tool by its name), how many steps it took and for how long. When nothing comes from it for 20 seconds the line says
so, and after 90 it says that it may be stuck. A tool at work or a question to you doesn't count as silence.

A call that failed and that the agent got past is folded with the finished ones, which say how many failed.
Click a step to see what it was called with and what it answered.

Tools that can't work on this computer (the ones for development, a camera that isn't there) aren't offered to
the agent, so it doesn't try them.

## What it changed

When it ends, a card says how long it took and lists each thing it made, changed or deleted. Click one to open it on
its page. **Undo** takes back one, **Undo all** takes back the whole request. If you changed the same thing since, it
says so instead of losing your change. What happened outside your setup (a message sent, a scene in OBS) isn't on
the list and can't be taken back from here.

## Your chats

On the whole page (**Open full workspace**) your chats are in a column at the left. In the small panel they are under
the clock. The search looks at everything that was said. You can start a second chat or read an old one while one
works, and a line says where the work is. One request runs at a time. **Copy the whole chat** copies it as text.

If Streamerz is behind another window when the work ends or needs you, the system shows a notification.

## When something goes wrong

The assistant goes on by itself, from where it was:

- **The connection dropped, or the provider is busy**: after 3 seconds, then longer each time.
- **You reached a usage limit**: when the limit ends. The chat says when that is. Pick another model or agent to
  go on at once.
- **The agent went silent or crashed**: it is started again. It is told which of its calls finished, so it
  doesn't do them twice.
- **Streamerz closed or crashed**: your chats are kept on this computer (`ai-chats.json`, readable only by you). One
  that was cut off a moment ago goes on, an older one has a **Continue** button.

The chat shows what it waits for, and **Stop** ends the wait. It asks you only when you are needed: to sign in, to
add credit, or when a limit ends in more than a day. Every case is in [RECOVERY.md](RECOVERY.md).

## Status and sounds

The button is at the right end of the bottom bar. Drag it out to have it float over the page, and drop it on the bar
to put it back. It shows what the assistant is doing by colour: working, waiting for your answer, finished, or
stopped with a problem. A short sound plays when it finishes and another when it needs you or fails. They
play on the monitor output (**Sounds**, Output), so with a separate device your viewers don't hear them.
Turn them off in **AI & MCP**.

## Recipes

A recipe is a job with its steps written down: which example to start from, which tools to use and what to
check. Pick one, add what you want in your own words, and send. The agent gets the steps, and the chat
shows only your request.

There are recipes for overlays (a whole look, alerts, a chat box, waiting screens, a goal, socials, TikTok
gifts), the stream (a check before going live, vertical scenes, transitions), chat (a command, thanks, reminders, song
requests, an action with AI in it) and fixing problems. Write your own with **New recipe**. Any other assistant reads the same ones
with the MCP tool `recipes`.

## In your actions

The same agents can work inside your actions, with no chat open and no window. Three steps do it, and they go
with every other step Streamerz has:

| Step | What it gives |
| --- | --- |
| **Get Recent Chat** | What was said since it last ran, or in the last minutes |
| **Ask AI** | An answer in variables: a text, yes or no, a number, several values, or a list |
| **For Each** | Runs your steps for each item of a list, as the viewer the item is about |

Some things they make:

- **Every 5 minutes, kind viewers win points and rude ones lose them.** Timer, Get Recent Chat, Ask AI (a list,
  `change = -10 to 10`), For Each with Global (Set) on the user. The template **Nice or naughty (AI)** is this one, ready to change.
- **What did I miss?** `!recap`, Get Recent Chat (the last 10 minutes), Ask AI (a text, reading `%chatLog%`), Reply.
- **The room follows the chat.** Timer, Get Recent Chat, Ask AI (one word for the mood), Switch, and a scene, a light or a sound for each.
- **Is this a question for me?** For a small chat, on each message: Ask AI (yes or no, reading `%message%`), If/Else, and a pin or a sound.
- **Best joke of the hour.** Timer, Get Recent Chat, Ask AI (a list with one item), For Each, and a shoutout.
- **Name the stream.** Ask AI (several values: a title and a poll question), Update Stream, Create Poll.

You can also just ask for it: the assistant knows these steps.

What to know:

- It works with Claude Code and Codex, which can be kept from every tool. What viewers write can ask for anything, so
  the agent reads it with nothing in its hands, and only the values you asked for come back, inside your range.
- `%chatText%` has numbers in place of names. `%chatLog%` has the names.
- Each question counts towards your own limits with that agent. The quick model is used unless you pick one, and
  nothing is asked while nobody writes.
- When there is no answer, the action stops, says so once, and the chat waits for the next time.

## What it sees

With **Attach the page I'm on**, a message carries what the page shows, without passwords, links, file paths
or chat text. A long page is shortened to 32 KB; the agent reads the rest with its tools when it needs it.
**Inspect** shows exactly what will be sent. The same page isn't sent twice in one chat.

The agent works in an empty folder of its own, with Streamerz's tools and no others: no shell, no files, no
web, none of its own plugins or hooks.

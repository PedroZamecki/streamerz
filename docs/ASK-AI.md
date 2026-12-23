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

## Permissions

Each chat has one of three, and Settings has the one new chats start with:

| Permission | Its own changes to Streamerz | Deleting, OBS, your stream |
| --- | --- | --- |
| Confirm changes | Asks | Asks |
| Apply directly | Runs (edits to actions have an undo) | Asks |
| Full access | Runs | Runs |

**Always allow in this chat** on a question allows that same operation for the rest of the chat. Reading
never asks. Passwords, raw OBS requests and the like stay out of reach with every permission.

Only the Streamerz window can allow something or give full access. A program connected through MCP can't
answer for you.

## While it works

The last line of the chat says what the agent does right now (thinking, writing, preparing a call, using a
tool by its name), how many steps it took and for how long. When nothing comes from it for 20 seconds the line says
so, and after 90 it says that it may be stuck. A tool at work or a question to you doesn't count as silence.

A call that failed and that the agent got past is folded with the finished ones, which say how many failed.
Tools that can't work on this computer (the ones for development, a camera that isn't there) aren't offered to
the agent, so it doesn't try them.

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

The button shows what the assistant is doing by colour: working, waiting for your answer, finished, or
stopped with a problem. A short sound plays when it finishes and another when it needs you or fails. They
play on the monitor output (**Sounds**, Output), so with a separate device your viewers don't hear them.
Turn them off in **AI & MCP**.

## Recipes

A recipe is a job with its steps written down: which example to start from, which tools to use and what to
check. Pick one, add what you want in your own words, and send. The agent gets the steps, and the chat
shows only your request.

There are recipes for overlays (a whole look, alerts, a chat box, waiting screens, a goal, socials, TikTok
gifts), the stream (a check before going live, vertical scenes, transitions), chat (a command, thanks, reminders, song
requests) and fixing problems. Write your own with **New recipe**. Any other assistant reads the same ones
with the MCP tool `recipes`.

## What it sees

With **Attach the page I'm on**, a message carries what the page shows, without passwords, links, file paths
or chat text. A long page is shortened to 32 KB; the agent reads the rest with its tools when it needs it.
**Inspect** shows exactly what will be sent. The same page isn't sent twice in one chat.

The agent works in an empty folder of its own, with Streamerz's tools and no others: no shell, no files, no
web, none of its own plugins or hooks.

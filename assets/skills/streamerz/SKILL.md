---
name: streamerz
description: Set up and change Streamerz (stream automation for Twitch, YouTube, Kick and TikTok) through its MCP server. Use for chat commands, alerts, timers, overlays, OBS and account setup, and for checking that a stream setup works.
---

# Streamerz

Streamerz runs on the user's computer. Its MCP server (`streamerz`, or `streamerz-dev` for a
development build) reads and changes the running app. Changes apply at once.

## Workflow

1. Look first: call `setup_overview`. It says what is connected, what is installed on this computer
   (OBS, music apps, assistants) and what is already set up. Never guess.
2. Call `recipes`: when one matches the request (a look, alerts, a chat box, a command, song requests, a
   check before going live...), read it with its `id` and follow its steps.
3. Change with the high-level tools, not raw JSON:
   - `list_templates` and `add_template` for common jobs (thank follows, socials timer, song requests).
   - `create_chat_command` for a command that answers in chat.
   - `create_simple_automation` for "when X happens, do Y". Keep `dryRun: true`.
   - `patch_entity` to change some fields of an existing item by key.
   - `configure_obs_quickstart` to connect OBS Studio.
4. Check: call `doctor` at the end of every task. Fix every blocker it lists, explain the warnings,
   and run it again until it is clean.

## Rules

- Ask before deleting anything, before changing another program (OBS, a browser, an assistant's
  config) and before anything that posts to a live channel.
- Say what you will change before you change it, then say what changed.
- Never ask for or print passwords and tokens. Logins happen in the Streamerz window.
- Answer in the language the user writes in.
- An overlay must look made for this streamer, not generated: a font with character, real pictures, their two
  colours. No system font, dark rounded glass boxes, purple gradients or glows. `docs` with the guide `OVERLAYS`,
  section "Style", says how; `overlay_look` and `overlay_art` have the colours, fonts and free pictures.

## Gotchas

- Overlays need the HTTP server on. `doctor` reports it as a blocker when it is off.
- Use `core_status` or `setup_overview` for connection health. `status`, `log`, `fire_trigger`,
  `inject_chat` and `chat_out` only work when Streamerz runs with `STREAMERZ_DEV=1`.
- `save` replaces a whole item. Prefer `patch_entity`; if you must use `save`, call `get` first.
- A command alias is unique. `create_chat_command` refuses one already in use: pick another or patch
  the existing command.
- Chat variables: `%user%` (who wrote), `%rawInput%` (text after the command), `%commandSource%`
  (the platform). `docs` and `describe` list each type's own variables.
- Trigger and sub-action type codes come from `list_triggers`, `list_subactions` and `describe`.
  Never invent a code.
- A platform that is not connected skips its steps. `doctor` says which logins or channels are missing.

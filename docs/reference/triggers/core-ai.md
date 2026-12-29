# Core / AI (triggers)

What starts an action with an AI in it. Streamerz only: Streamer.bot does not have it, and skips it in an export. [Ask AI](../../ASK-AI.md#an-ai-that-answers-chat) has a template that uses it.

## Chat Gathered

- Kind: trigger
- Code: 99343
- Type: ChatGathered
- Category: Core/AI
- Needs: a chat to read

Fires with the messages worth an answer, a few at a time, so that an AI is asked once and not at every message.

### When

The first message that fits starts the wait. When it ends, the action runs with every message that fit meanwhile. With no words and both switches off, every message fits. While nobody says anything that fits, nothing runs.

### Fields

| Field | Key | What it holds |
| --- | --- | --- |
| Words that count | `words` | One a line, a command, a name or a few words. Whole words, in any case. |
| Questions count | `questions` | On: any message with a question mark. |
| What is said to me or the bot counts | `mentions` | On: messages with your name or the bot's, and replies to either. |
| Wait after the first message | `wait` | In seconds. Empty: 0. |
| Run at once with this many messages | `most` | They don't wait for the time to end. Empty: 20. It is also the most of one run: while it rests, the newest stay. |
| Least time between two runs | `pause` | In seconds. What comes meanwhile waits for it. Empty: 0. |
| Leave each viewer out for this long after | `viewerPause` | In seconds, after a run with something of theirs. Empty: 0. |
| Platforms | `platforms` | The platforms to read, ticked. None ticked: all of them. |
| Skip commands | `skipCommands` | On (the default): messages that start with `!` are left out, except the ones with your words. |
| Include what I write | `streamer` | On: your own messages count too. What Streamerz sent as you never does. |
| Leave out | `skipUsers` | One a line: bots. The bot account of Streamerz is always left out. |

Any of them takes a variable of the action's group, as `%group.words%`.

### Arguments

- `chatText`, `chatLog`, `chatCount`, `chatViewerCount` and `chatViewers`: the messages, as in [Get Recent Chat](../subactions/core-ai.md). In For Each each viewer brings `msgId`, their newest message, to reply to.
- Plus `triggerId`, `triggerName`, `triggerCategory` and `eventSource`.

### Notes

- Whispers are never read, and a message that a moderator deleted while it waited is left out.
- What waits is only in memory: when Streamerz closes, those messages aren't answered later.

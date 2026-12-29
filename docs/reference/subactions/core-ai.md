# Core / AI (sub-actions)

Steps that put an AI inside an action, to combine as you like: Get Recent Chat reads what was said, Ask AI answers anything about it, and [For Each](core-logic.md) does something for each viewer of the answer. Streamerz only: Streamer.bot does not have them, and skips them in an export. [Ask AI](../../ASK-AI.md#in-your-actions) has examples.

## Get Recent Chat

- Kind: sub-action
- Code: 99340
- Type: GetRecentChat
- Category: Core/AI
- Needs: a chat to read

Gives what was said in chat, on every platform or the ones you pick, since the step last ran or in the last minutes. Chat is kept in memory only while an action that is on has this step, the newest 500 messages.

### Fields

| Field | Key | What it holds |
| --- | --- | --- |
| Which messages | `which` | New since this step last ran (0) or The last minutes (1). |
| Minutes | `minutes` | How many, for The last minutes. |
| Platforms | `platforms` | The platforms to read, ticked. None ticked: all of them. |
| Fewest messages | `least` | With fewer, they are left for the next time. Empty: 1. |
| Most messages | `most` | Only the newest ones. Empty: 200. |
| Skip commands | `skipCommands` | On (the default): messages that start with `!` are left out. |
| Include what I write | `streamer` | On: your own messages count too. |
| Leave out | `skipUsers` | One a line: bots. The bot account of Streamerz is always left out. |
| Stop the action when there aren't enough | `stopWithout` | On (the default): the steps after it don't run, so an AI isn't asked about nothing. |

### Arguments

- `chatText`: a line for each viewer, their number and what they wrote, with no names. Made for Ask AI, whose list is then about these viewers.
- `chatLog`: the messages in the order they came, as `name: message`.
- `chatCount`: how many messages.
- `chatViewerCount`: how many viewers.
- `chatViewers`: the viewers as a list for For Each, each with `viewer` (the number), `user`, `userName`, `userId`, `userType`, `msgId` (their newest message, to reply to) and `said`.

### Notes

- Whispers are never read, nor is a message that a moderator deleted.
- When Ask AI gets no answer, the messages are new again for the next time.

## Ask AI

- Kind: sub-action
- Code: 99341
- Type: AskAi
- Category: Core/AI
- Needs: an [AI service](../../ASK-AI.md#ai-services) set up, or an AI agent that can work with no tools (see [Ask AI](../../ASK-AI.md#in-your-actions)), installed and signed in

Asks an AI service or the AI agent on this computer one question and puts the answer in variables: a text, yes or no, a number, several values, or a list for For Each. The agent has no tools and can change nothing. It uses your own account with it, so each question counts towards its limits.

### Fields

| Field | Key | What it holds |
| --- | --- | --- |
| What to ask | `prompt` | The question, in your words. Variables are filled in first. |
| Text to read | `reads` | What the question is about, such as `%chatText%`, `%chatLog%` or `%message%`. Put what viewers wrote here and not in the question: the AI is told never to do what this text asks. |
| The answer is | `answer` | A text (0), Yes or no (1), A number (2), Several values (3) or A list, for For Each (4). |
| Values to give | `fields` | For several values or a list: one a line, its name and what it holds, as `score = how kind, -10 to 10`. Only these are kept. |
| Lowest number | `least` | Numbers in the answer are never under it. |
| Highest number | `most` | Numbers in the answer are never over it. |
| Longest text | `maxLength` | In characters. Up to 500 a text is one line that can't be a command, fit for chat. Empty: 400. |
| Answer goes in | `variableName` | The name of the variable. Empty: `aiAnswer`. |
| Agent | `agent` | An AI service (`service:<id>`, or its name), or one of the agents on this computer that can work with no tools. Empty: the default AI service, else the agent Ask AI uses. |
| Model | `model` | Empty: the one set in the service, or the agent's quick one, which is enough for most questions. |
| Wait at most | `timeout` | In seconds, 5 to 600. Empty: a minute. |
| Stop the action when there is no answer | `stopWithout` | On (the default): the steps after it don't run. |

### Arguments

- `aiAnswer`: the answer (Answer goes in names it otherwise). Yes or no is `True` or `False`. A list or several values are JSON.
- With Several values, each one is a variable too, by its name.
- `aiCount`: how many items a list has.
- `aiOk`: `True` when there was an answer.
- `aiError`: what went wrong, else empty.

### Notes

- With `%chatText%` as the text, each item of a list is one viewer (`viewer`), at most once, and only one who spoke.
- At most two questions run at once and six wait. Give a command that asks an AI a cooldown: every question uses your quota.
- After a usage limit or a missing sign-in the agent is left alone for a while. Running the action by hand asks at once.

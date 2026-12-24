Build an action with an AI inside it: something that needs chat, or any text, to be understood.

1. Three steps do it, with any others around them. `describe` each before use: Get Recent Chat (sub-action 99340), Ask AI (99341) and For Each (99342, which holds its own `subActions`).
2. Say what should start it. For chat as a whole, a timer (a few minutes) and Get Recent Chat. For one message, a command, with Ask AI reading `%rawInput%`. Every question uses the streamer's own quota with the agent: give a command a cooldown, and don't ask on every message of a busy chat.
3. In Ask AI put the question in `prompt` and what viewers wrote in `reads`, never the other way round. Pick the shape of the answer: a text, yes or no, a number, several values, or a list. For a list or several values name each value in `fields`, one a line (`change = -10 to 10, how kind`), and set `least` and `most`.
4. For something about each viewer, read `%chatText%`, answer with a list, and use For Each with `%aiAnswer%`. Inside it `%user%` is that viewer: Global (Set) on the user, a group, a timeout or a message act on them. Don't time out or ban on an AI's word alone unless the streamer asked for exactly that.
5. For a summary read `%chatLog%`, which has the names, and answer with a text.
6. The template `Nice or naughty (AI)` is a whole example (points for kind viewers). `list_templates` and `add_template` when that is what they want, then change its settings.
7. Try it: write a few messages in chat, then `run_action`. `action_history` shows every variable of the run, `aiError` says what went wrong. Then `doctor`.
8. Say what it reads and how often, and that chat goes to the agent they use.

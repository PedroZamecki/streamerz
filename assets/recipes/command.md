Add a chat command.

1. From the request, take: the word, what it answers, who may use it, on which platforms, and how often. Ask only for the answer's text when it can't be guessed.
2. `list_templates`: use one if it already does this. Otherwise `create_chat_command`, first with `dryRun: true`.
3. Good defaults: everyone, every platform, 10 seconds between uses for everyone. Variables: `%user%` who wrote, `%rawInput%` the text after the command.
4. When it does more than answer (a sound, a scene, a counter), add steps to its action with `patch_entity`; find each step with `list_subactions` and `describe`. Ready sounds: `sounds` with `op: list`, under `builtIn`.
5. `run_scenario` with a made-up message, read what it would send, then `doctor`.

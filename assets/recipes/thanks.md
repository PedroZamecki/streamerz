Thank people in chat for following, subscribing, gifting, tipping and raiding.

1. `setup_overview` for the platforms, `list_actions` for thanks that already exist: change those instead of adding a second one.
2. `list_templates` has them ready (thank follows, subscriptions, gifted subs, cheers and Super Chats, raid welcome). Add what is missing with `add_template`.
3. Rewrite the texts in the streamer's language and tone, two or three versions each picked at random, short enough for one line. Use the event's own values (`%user%`, `%amount%`, `%viewers%`): check them with `describe`.
4. A burst must not flood the chat: gifted subs are thanked once for all of them, and follows with a wait between messages.
5. `run_scenario` each one, then `doctor`.

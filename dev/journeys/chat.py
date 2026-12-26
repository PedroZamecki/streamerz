"""The pretend viewer is external input. Only a person at the keyboard edits commands."""
from floating import wait


def message(w, text):
    w.ask("InjectChat", platform="twitch", user="Sam", userId="23", role="viewer", text=text)


def command(w):
    w.start()
    w.ask("SimulateChatConnection", platform="twitch", connected=True)
    w.observe("Start with a connected chat", "The sidebar offers Commands and Chat.", "Commands")
    w.click("Commands", "Built-in commands and Add are visible.", "Add")
    w.click("Add", "The new command form asks what to listen for and how to reply.", "Reply text")
    w.type("Commands", "!journey")
    w.type("Reply text", "Hello Sam")
    w.click("Add command", "A new enabled !journey row appears.", "!journey")
    for reply in ("Hello Sam", "Welcome Sam"):
        w.click("Chat", "Chat offers history or shows the previous exchange.",
                "Turn on chat history" if reply == "Hello Sam" else "Clear")
        if w.has("Turn on chat history"):
            w.click("Turn on chat history", "Chat is ready to display messages.", lambda: not w.has("Turn on chat history"))
        w.begin("Sam sends !journey", f"Chat shows the command and the answer {reply}.")
        w.desk.hand("to", 20, 20)
        w.respond(lambda: message(w, "!journey"))
        w.check(None)
        sent = wait(lambda: w.ask("GetChatOut")["messages"], 3)
        if [m["text"] for m in sent] != [reply]:
            w.fail(f"Expected {reply}, got {sent}")
        w.click("Commands", "The command is still in the list.", "!journey")
        w.click("!journey", "Its row is selected and can be edited or deleted.", "Edit", role="Cell")
        if reply == "Hello Sam":
            w.click("Edit", "The form has the old reply.", "Reply text")
            w.type("Reply text", "Welcome Sam")
            w.click("Save", "The editor closes and the command stays enabled.", lambda: not w.has("Reply text"))
    w.click("Delete", "A confirmation names !journey.", "Delete !journey")
    w.click("Delete !journey", "Only built-in commands remain.", lambda: not w.has("!journey"))

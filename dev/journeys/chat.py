"""The pretend viewer is external input. Only a person at the keyboard edits commands."""
import json
from pathlib import Path
import threading

from floating import wait
import harness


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


def pretend_extension(token):
    """A browser whose TikTok page answers who is logged in, and nothing else. Close its socket to end it."""
    hello = dict(op="hello", token=token, protocol=2, version="99.0.0", features=["telemetry", "once"], ledger="journey")
    link = harness.Ws(path="/streamerz/tiktok", origin="chrome-extension://lhijoeeghjcohapolkfkacipklhbnecc", first=hello)

    def answer():
        while True:
            try:
                asked = link.read()
                if "id" not in asked:
                    continue
                reply = dict(status=200, body="")
                if asked["op"] == "page":
                    reply = dict(params=dict(aid="1988", device_id="42"), page="journey")
                elif "/passport/web/account/info/" in asked.get("url", ""):
                    reply = dict(status=200, body=json.dumps(dict(data=dict(username="creator", user_id_str="7"))))
                link.send(dict(id=asked["id"], **reply))
            except (OSError, ValueError):
                return

    threading.Thread(target=answer, daemon=True).start()
    return link


def tiktok_sending(w):
    """A live can be read while the paired browser is gone. Never launch it in dev mode."""
    w.start(tiktok=dict(bridgeToken="ab" * 32, manualConnect=True))
    w.expected.append(r"\[WARN\] TikTok: TikTok chat cannot send\. Open the browser with the Streamerz extension and check Accounts > TikTok\.")
    w.expected.append(r"\[WARN\] Keyring unavailable .*")
    w.observe("Start with a paired browser offline", "Accounts is available in the sidebar.", "Accounts")
    w.click("Accounts", "The platform tabs include TikTok.", lambda: w.entries("TikTok"))
    tab = next(e["label"] for e in w.entries("TikTok") if e["label"].split(",")[0] == "TikTok")
    w.click(tab, "The browser account is waiting for the extension.", "Set up")
    w.ask("SimulateChatConnection", platform="tiktok", connected=True)
    w.observe("The live starts without the browser", "The browser account explains how to restore sending.",
              lambda: "TikTok chat cannot send" in w.log.read_text(), seconds=12)
    w.click("Set up", "The same warning and the available browsers are visible.", "Close")
    w.click("Close", "The browser account still needs attention.", "Set up")
    w.ask("SimulateChatConnection", platform="tiktok", connected=False)
    w.observe("The live ends", "The warning clears and the browser account returns to waiting.")
    label = "Reopen the browser in the background to send chat"
    w.click("TikTok settings", "The switch that reopens the browser is on.", label)
    w.click(label, "The switch is off.", lambda: w.has(label))
    w.click("OK", "The choice is saved.", lambda: not w.has(label))
    w.click("TikTok settings", "The switch is still off.", label)
    w.click("Cancel", "The form closes.", lambda: not w.has(label))


def tiktok_refusing(w, locale="en_US"):
    """TikTok answers the browser with nothing usable: Accounts says where to look, and stops once it's over."""
    w.words = words = json.loads((Path(__file__).resolve().parents[2] / f"assets/locales/{locale}.json").read_text())
    w.start(locale=locale, window=dict(w=1152, h=820), tiktok=dict(bridgeToken="ab" * 32, manualConnect=True))
    w.expected.append(r"\[WARN\] Keyring unavailable .*")

    def shown(text):
        # The card's state is drawn without a name of its own, so its words come from the model the window draws.
        view = w.ask("StreamerzCoreView", domain="accounts", view=dict(tab="tiktok"))
        return text in json.dumps(view, ensure_ascii=False)

    accounts, refusing = words["nav.page.accounts"], words["accounts.tiktok_sending.refusing"]
    w.observe("Start with a paired browser", "Accounts is available in the sidebar.", accounts)
    w.click(accounts, "The platform tabs include TikTok.", lambda: w.entries("TikTok"))
    w.click(next(e["label"] for e in w.entries("TikTok") if e["label"].split(",")[0] == "TikTok"),
            "The browser account is waiting for the extension.", words["btn.set_up"])
    browser = pretend_extension("ab" * 32)
    w.observe("The browser connects", "The browser account names who is logged in.", lambda: shown("@creator"), seconds=12)
    w.ask("SimulateChatConnection", platform="tiktok", connected=True, refusing=True)
    w.observe("TikTok takes nothing from the browser", "The browser account says to look at tiktok.com there.",
              lambda: shown(refusing))
    if w.ui("resize 640 720") != "ok":
        raise RuntimeError("Cannot resize Accounts")
    w.observe("Narrow the window", "The whole warning can still be read.", lambda: shown(refusing))
    w.ask("SimulateChatConnection", platform="tiktok", connected=False)
    w.observe("The live ends", "The browser account names who is logged in again.",
              lambda: shown("@creator") and not shown(refusing))
    browser.s.close()
    w.observe("The browser closes", "The browser account returns to waiting.", lambda: not shown("@creator"))


def tiktok_refusing_pt(w):
    tiktok_refusing(w, "pt_BR")


def links(w, locale="en_US"):
    """The plain card is usable even offline. Public details and artwork can arrive later."""
    w.words = words = json.loads((Path(__file__).resolve().parents[2] / f"assets/locales/{locale}.json").read_text())
    w.start(locale=locale, window=dict(w=1152, h=820, chat=dict(saveHistory=True)))
    w.ask("SimulateChatConnection", platform="twitch", connected=True)
    w.observe("Look at Chat, the page it opens on", "Chat is connected and offers Options.", words["chat.options"])
    video = "https://www.youtube.com/watch?v=dQw4w9WgXcQ"
    song = "https://open.spotify.com/track/4uLU6hMCjMI75M1A2tKUQC"
    clip = "https://clips.twitch.tv/AwkwardHelplessSalamanderSwiftRage"
    message(w, "https://youtu.be/dQw4w9WgXcQ?si=example")
    message(w, song)
    message(w, "https://youtube.com.evil.net/watch?v=dQw4w9WgXcQ")
    message(w, clip)
    w.observe("Sam shares three links and a lookalike", "Three cards appear. The lookalike stays plain text.",
              lambda: all(w.has(url) for url in (video, song, clip)))

    def settled():
        lines = w.ask("StreamerzCoreView", domain="chat")["chat"]["lines"]
        cards = [link for line in lines for link in line.get("links", [])]
        return len(cards) == 3 and all(card["state"] != "pending" for card in cards)

    w.observe("Read the links", "Each card has a title or its site and address. The artwork keeps its shape.",
              settled, seconds=40)
    w.click(video, "Only Open link and Copy link are offered.", words["chat.link_copy"], button=3)
    w.click(words["chat.link_copy"], "The menu closes.", lambda: not w.has(words["chat.link_copy"]))
    w.click("Sam", "Sam's recent messages include the same cards.", words["dialogs.close"])
    w.click(words["dialogs.close"], "The conversation is visible again.", words["chat.options"])
    if w.ui("resize 640 720") != "ok":
        raise RuntimeError("Cannot resize Chat")
    w.observe("Narrow the window", "The cards still have two lines and a picture box.", video)
    w.click(words["chat.options"], "Chat options open.", words["chat.opt_time"])
    x, y = w.at(words["chat.opt_time"])
    w.ui(f"wheel {x} {y} 2000")
    w.observe("Scroll to Link previews", "The master switch and all six sites are visible.", "SoundCloud")
    w.click("Spotify", "Only the Spotify preview is turned off.", lambda: not w.has(song))
    w.keys("Escape")
    w.observe("Close options", "The song remains as text. The video and clip still have cards.",
              lambda: w.has(video) and w.has(clip) and not w.has(song))


def links_pt(w):
    links(w, "pt_BR")

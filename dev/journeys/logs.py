"""Looking back at what went wrong: the Log page."""
import gzip
import json
import time
from pathlib import Path

# A live that ended an hour ago, where Kick refused a message. Its lines are as Streamerz writes them.
PAST = """# {day} Streamerz v1.17.2
19:02:11.012 [INFO] Started: Streamerz v1.17.2, windows x86_64, Windows 11 25H2 (build 26200), language en_US, 34 of 40 actions on, 52 commands
19:02:12.480 [DEBUG] Request GET id.twitch.tv/oauth2/validate: 200 in 214 ms
19:02:13.105 [INFO] Twitch: connected (@creator, session 1)
19:02:14.870 [INFO] Kick: connected (@creator, chatroom 42)
19:02:16.301 [INFO] TikTok: connected to @creator's live (room 7)
20:31:07.215 [DEBUG] Command Dance on kick: ran, 1 actions, and its reply
20:31:07.402 [DEBUG] Action Dance (started by Command Triggered): ran in 180 ms
20:31:09.044 [DEBUG] Request POST api.kick.com/public/v1/chat: 400 in 131 ms: {{"message":"Invalid request","data":{{"reply_to_message_id":"message was deleted"}}}}
20:31:09.046 [WARN] Kick: a reply was refused, sent again as a message (HTTP 400: message was deleted)
20:31:09.390 [DEBUG] Kick: message sent in 477 ms
20:44:51.730 [DEBUG] TikTok: asked the browser for fetch webcast.tiktok.com/webcast/room/chat/: failed after 15002 ms (TikTok didn't answer)
20:44:51.733 [ERROR] TikTok: a message was not sent: TikTok didn't answer (24 characters as the broadcaster; the one before was sent 3 min ago)
20:44:52.118 [DEBUG] How things stand: running for 1 h 42 min, 61 MB, Twitch connected, Kick connected, TikTok connected, OBS connected
21:36:40.002 [INFO] Asked to close: saving and quitting
"""


def log(w, locale="en_US"):
    """A person looks for what failed in their last live, sees what led to it, and saves it to send."""
    w.words = words = json.loads((Path(__file__).resolve().parents[2] / f"assets/locales/{locale}.json").read_text())
    hello = dict(id="hello", name="Hello", enabled=True, command="!hello", sources=65535, userCooldown=60, response="Hello!")
    # Opening the folder is another program's part.
    opener = w.folder / "bin/xdg-open"
    opener.parent.mkdir()
    opener.write_text("#!/bin/sh\n")
    opener.chmod(0o755)
    w.env["PATH"] = f"{opener.parent.resolve()}:{w.env['PATH']}"
    w.start(locale=locale, window=dict(w=1152, h=820, chat=dict(saveHistory=True)), commands=[hello])
    folder = next(w.home.glob("**/latest.log")).parent
    ended = int(time.time()) - 3600
    past = PAST.format(day=time.strftime("%Y-%m-%d", time.localtime(ended - 86400)))
    (folder / f"{ended - 86400}.log.gz").write_bytes(gzip.compress(past.encode()))
    for _ in range(2):
        w.ask("InjectChat", platform="twitch", user="Sam", text="!hello")

    def lines():
        return [e["label"] for e in w.entries("") if ": " in e["label"] and e["label"][:2].isdigit()]

    def shows(text):
        return any(text in label for label in lines())

    page = words["nav.page.log"]
    x, y = w.at(words["nav.page.groups"])
    w.ui(f"wheel {x} {y} 2000")
    w.observe("Scroll the sidebar", "Log is there.", page)
    w.click(page, "The lines of this run, the newest at the bottom.", lambda: shows("Streamerz"))
    def pick(list_, key, steps, action, expected, until):
        w.click(words[list_], "Its choices open.", None)
        w.begin(action, expected)
        w.respond(lambda: w.keys(*[key] * steps, "Return"), typed=True)
        w.check(until)

    pick("log.pick_level", "Up", 1, "Pick Everything", "The details too: Sam's second command waited for its cooldown.",
         lambda: shows("cooldown"))
    pick("log.pick_session", "Down", 1, "Pick the run before", "Last night's lines, with its problems in colour.",
         lambda: shows("not sent"))
    w.click(words["log.previous_problem"], "The failed message is picked, with what can be done with it.",
            words["log.show_around"])
    pick("log.pick_source", "Down", 3, "Pick Kick", "Only Kick's lines.", lambda: shows("refused") and not shows("TikTok"))
    refused = next(label for label in lines() if "a reply was refused" in label)
    w.click(refused, "What can be done with a line.", words["log.copy_all"], button=3)
    w.click(words["log.show_around"], "Everything around that line, whatever part it is of.",
            lambda: shows("Command Dance") and shows("TikTok"))
    w.click(words["log.show_all"], "The end of that run.", lambda: shows("Asked to close") and not w.has(words["log.show_all"]))
    w.type(words["log.search"], "message")
    w.observe("Wait for the lines", "Only lines with that word, which stands out.", lambda: shows("message") and not shows("Asked to close"))
    if w.ui("resize 640 720") != "ok":
        raise RuntimeError("Cannot resize Log")
    w.observe("Narrow the window", "The choices take two rows and the lines wrap.", lambda: shows("message"))
    w.click(words["log.save"], "It says where the file is and what isn't in it.", lambda: list(folder.glob("to-send/*.log.gz")))
    saved = gzip.decompress(next(folder.glob("to-send/*.log.gz")).read_bytes()).decode()
    if not all(part in saved for part in ("a message was not sent", "How things stand", "cooldown")):
        raise RuntimeError("The saved log misses something")


def log_pt(w):
    log(w, "pt_BR")

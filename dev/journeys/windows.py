"""Floating windows of your own. The web page is served from here."""
from contextlib import suppress
from functools import partial
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from threading import Thread
from pathlib import Path
import json
import os
import re
import signal
import subprocess as sp
import time

from PIL import ImageChops, ImageOps

from floating import stop

PAGE = """<!doctype html><style>body{margin:0;background:white;color:black;font:700 24px sans-serif}
main{position:fixed;inset:0;background:white}aside{background:#6d28d9;color:white;padding:16px}
@media(prefers-color-scheme:dark){aside{background:#007344}}</style><body>
<script>setTimeout(()=>{document.body.innerHTML='<main><aside>Rose x 5</aside>Chat is ready</main>'},60);
if(window.AudioContext)new AudioContext()</script></body>"""


# The private desktop has a bus and no screen reader, and this computer may lack the sound of WebKit. Told once, not per window.
NOBODY_THERE = [r"\[WARN\] \w+: .*Can't connect to a11y bus: Could not connect: No such file or directory"]
NO_SOUND = r"\[WARN\] Web pages have no sound or video\. Install [\w.-]+\."


def sound(w):
    """A computer without it is told in one line, however many windows open."""
    said = re.findall(NO_SOUND, w.log.read_text(errors="replace"))
    w.expected.append(NO_SOUND)
    assert len(said) <= 1, said


class Quiet(SimpleHTTPRequestHandler):
    def log_message(self, *_):
        pass


def shown(w, name):
    """A page is on the screen once it is loaded."""
    return (w.ask("StreamerzFloatingChat", op="read", window=name)["window"] or {}).get("page") == "ready"


def shortcuts(w):
    if w.desk.wayland:
        # A test desktop has a keyboard only while one types. Without one, a window is never active.
        w.stack.callback(stop, sp.Popen(["wtype", "-s", "100000", "-k", "Shift_L"], env=w.desk.env))
    w.start()
    w.observe("Start Streamerz", "Floating is in the sidebar.", "Floating")
    w.click("Floating", "The page offers a new window.", "New window")
    w.click("New window", "The form asks for a name.", "Name", role="Button")
    w.click("Screen and size", "One button sets the lock shortcut.", "Record shortcut")
    w.click("Record shortcut", "The recorder explains how to cancel.", "Press the keys")
    w.keys("Escape")
    w.observe("Press Esc", "The form stays open with no shortcut.", "Record shortcut")
    w.click("Record shortcut", "The next press belongs to the recorder.", "Press the keys")
    if w.desk.wayland:
        w.desk.run("wtype", "-s", "120", "-M", "ctrl", "-k", "k", "-m", "ctrl")
    else:
        w.keys("ctrl+k")
    w.observe("Press Ctrl+K", "The shortcut appears and the palette stays closed.", "Ctrl+K")
    w.click("Choose from list", "The manual picker offers modifiers and a key list.", "Shift")
    w.click("Shift", "Shift joins the shortcut.", "Ctrl+Shift+K")
    w.click("Clear", "The shortcut is off.", "Record shortcut")
    w.click("Cancel", "The new window is discarded.", lambda: not w.has("Cancel"))


def abnt2(w):
    """A Brazilian keyboard: every key is recorded as the sign printed on it."""
    if w.desk.wayland:
        raise RuntimeError("Only X11 lets a test choose the keyboard")
    w.desk.run("setxkbmap", "-model", "abnt2", "-layout", "br")
    w.start()
    w.observe("Start Streamerz", "Floating is in the sidebar.", "Floating")
    w.click("Floating", "The page offers a new window.", "New window")
    w.click("New window", "The form asks for a name.", "Name", role="Button")
    w.click("Screen and size", "One button sets the lock shortcut.", "Record shortcut")
    shown = "Record shortcut"
    # The X code of each key's place, and what a Brazilian keyboard prints there.
    for code, sign in [(47, "Ç"), (61, ";"), (49, "'"), (97, "/"), (34, "´"), (51, "]"), (35, "["), (48, "~"),
                       (94, "\\"), (107, "Print Screen"), (91, "Num ,"), (129, "Num .")]:
        w.click(shown, "The recorder waits for a key.", "Press the keys")
        w.keys("shift+ctrl+" + str(code))
        shown = "Ctrl+Shift+" + sign
        w.observe(f"Press Ctrl+Shift and the {sign} key", f"The shortcut is {shown}.", shown)
    w.click("Choose from list", "The manual picker offers modifiers and a key list.", "Shift")
    x, y = w.at("Ctrl")
    w.click((x + 40, y + 30), "The list opens with a search field.", None, action="Open the key list")
    w.begin("Type ç", "Only Ç is left.")
    w.respond(lambda: w.keys("47"), typed=True)
    w.check(None)
    w.keys("Return")
    w.observe("Press Enter", "Ç is the shortcut's key.", "Ctrl+Shift+Ç")
    w.click("Choose from list", "The picker opens again.", "Shift")
    x, y = w.at("Ctrl")
    w.click((x + 40, y + 30), "The list opens with a search field.", None, action="Open the key list again")
    w.begin("Type /", "The slash key comes first.")
    w.respond(lambda: w.keys("97"), typed=True)
    w.check(None)
    w.keys("Return")
    w.observe("Press Enter", "/ is the shortcut's key.", "Ctrl+Shift+/")
    w.click("Clear", "The shortcut is off.", "Record shortcut")
    w.click("Cancel", "The new window is discarded.", lambda: not w.has("Cancel"))


def windows(w):
    site = w.home / "site"
    site.mkdir()
    (site / "index.html").write_text(PAGE)
    server = ThreadingHTTPServer(("127.0.0.1", 0), partial(Quiet, directory=site))
    Thread(target=server.serve_forever, daemon=True).start()
    w.stack.callback(server.shutdown)
    w.bus()
    w.start()
    w.observe("Start Streamerz", "Floating is in the sidebar.", "Floating")
    w.click("Floating", "An empty page says what these are and offers a new one.", "New window")
    w.click("New window", "The form asks for a name and what it shows.", "Name", role="Button")
    w.type("Name", "Chat")
    w.click("Shows", "Chat, alerts, text, a web page and an overlay are offered.", None)
    w.begin("Pick Web page with the arrow keys", "Only what a web page needs is asked.")
    w.respond(lambda: w.keys("Down", "Down", "Down", "Return"), typed=True)
    w.check("Address")
    w.type("Address", "https://bad host")
    w.click("OK", "The address says how to fix it. The other fields stay as entered.",
            lambda: bool(w.entries("Enter the address")))
    assert not w.entries("Unexpected error") and not w.entries("Restart the application")
    w.type("Address", f"http://127.0.0.1:{server.server_port}/")
    # Use the app's own selection and the private desktop's clipboard. A failed paste leaves an invalid empty field.
    if w.desk.wayland:
        w.desk.run("wtype", "-s", "120", "-M", "ctrl", "-k", "a", "-k", "x", "-m", "ctrl")
    else:
        w.keys("ctrl+a", "ctrl+x")
    time.sleep(.2)
    w.observe("Cut the address", "The field is empty.")
    if w.desk.wayland:
        w.desk.run("wtype", "-s", "120", "-M", "ctrl", "-k", "v", "-m", "ctrl")
    else:
        w.keys("ctrl+v")
    time.sleep(.2)
    w.observe("Paste the address", "The address of the local page is back and the old error is gone.",
              lambda: not w.entries("Enter the address"))
    w.click("OK", "Chat is saved and its page opens.", lambda: not w.has("Cancel"), seconds=10)
    w.expected += NOBODY_THERE
    def settings():
        return w.ask("StreamerzFloatingChat", op="read", window="Chat")["settings"]

    w.observe("Wait for the page", "Green banner, light text, no white backdrop.",
              lambda: shown(w, "Chat"), seconds=15)
    assert settings()["id"] != "chat" and settings()["muted"]
    assert not re.search(NO_SOUND, w.log.read_text(errors="replace")), "a muted page asked for a sound package"
    # Only this test window changes. Missing sound should be reported once, even after reopening it.
    w.ask("StreamerzFloatingChat", op="set", window="Chat", settings={"muted": False})
    time.sleep(.65)
    w.drag((150, 48), (250, 120), "The page moves with the pointer.", lambda: settings()["x"] > 60,
           action="Drag the floating title bar")
    w.click("Center", "It comes to the middle of the screen.", None)
    w.click("Lock or unlock", "The bar goes away. Clicks go through.", lambda: settings()["locked"])
    w.click("Edit", "The preview moves clear of the form.", "Address")
    time.sleep(.35)
    w.click("Transparent background", "The preview shows the original white background.", None)
    time.sleep(.3)
    # A veil that feels the mouse is over it, too thin to see.
    white = lambda: min(w.desk.look().getpixel((75, 215))) >= 250
    assert white(), "no live opaque preview"
    w.click("Transparent background", "The page is see-through again.", None)
    time.sleep(.3)
    assert not white(), "no live transparent preview"
    w.click("Screen and size", "Position, size and the lock shortcut.", "Lock position")
    w.click("Cancel", "The window returns to its saved place.", lambda: not w.has("Cancel"))
    w.click("Show or hide", "The window goes away and stays in the list.", lambda: not settings()["enabled"])
    w.click("Show or hide", "The saved window opens again.", lambda: shown(w, "Chat"), seconds=15)
    w.click("Delete", "It asks first, and the window leaves the question alone.", "Cancel")
    middle = w.desk.look().crop((440, 260, 840, 320))
    assert (0, 115, 68) not in set(middle.getdata()) and (0, 116, 68) not in set(middle.getdata()), "it covers the question"
    sound(w)
    w.click("Delete", "Nothing is left.", lambda: not w.ask("StreamerzFloatingChat", op="list")["windows"], role="Button")


def styling(w, locale="en_US"):
    """The floating chat is styled in itself. What it looks like is read from the screen, and what was kept from Streamerz."""
    from journeys.chat import message
    w.words = words = json.loads((Path(__file__).resolve().parents[2] / f"assets/locales/{locale}.json").read_text())
    left, top, wide, high = 780, 20, 460, 640
    w.start(locale=locale, window=dict(w=760, h=700, tab="Chat", floatingWindows=[dict(
        id="chat", enabled=True, locked=False, x=left, y=top, width=wide, height=high, seconds=300)]))

    def kept(key="design"):
        return w.ask("StreamerzFloatingChat", op="read")["settings"][key]

    def word(text, below=0):
        """Where some words are in the window, as a person finds them: by reading."""
        shot = w.home / "window.png"
        for n in range(6):
            # Black on white, whatever colour the words have.
            r, g, b = w.desk.look().crop((left, top, left + wide, top + high)).split()
            light = ImageChops.lighter(ImageChops.lighter(r, g), b).resize((wide * 3, high * 3))
            ImageOps.invert(light).save(shot)
            # As scattered words, then as lines: each reads some the other misses.
            said = w.desk.run("tesseract", shot, "stdout", "--dpi", "300", "--psm", ("11", "6")[n % 2], "tsv", "quiet").decode().splitlines()[1:]
            rows = [row.split("\t") for row in said]
            first = text.split()[0]
            for row in rows:
                if row[-1].strip(":|-+").startswith(first) and int(row[7]) / 3 >= below:
                    x, y, width, height = (int(v) / 3 for v in row[6:10])
                    return left + x + width / 2, top + y + height / 2
            time.sleep(.1)
        raise RuntimeError(f"{text!r} can't be read in the window")

    if not w.desk.wayland:
        # No window manager here to put them side by side.
        w.desk.run("xdotool", "search", "--name", "Streamerz .dev", "windowmove", 0, 60)
    for text in ("Good luck today", "This is a longer message, so it needs a second line", "Hello"):
        message(w, text)
    w.observe("Sam writes", "The chat is over the desktop, with its bar on top.")
    tools = words["style.tools"]
    w.click(word(tools), "The tools open under the bar and the whole box can be pressed.", None, action=f"Press {tools}")
    w.click((left + 405, top + 56), "A made-up message is in the window, and in no other chat.", None, action="Press the message with a plus")
    plain, columns = words["style.look.default"], words["style.look.columns"]
    w.click(word(plain), "Every look is drawn as it is.", None, action="Open the looks")
    w.click(word(columns, 60), "The names go to a column of their own, on the right of it.",
            lambda: kept("look") == "columns", action=f"Pick {columns}")
    w.click((left + 40, top + 330), "The list closes and the tools stay.", None, action="Press beside the list")
    edge = left + 10 + (wide - 20) * .3 + 6
    w.drag((edge, top + high - 30), (edge + 88, top + high - 30), "The names' column is wider. The words use the rest.",
           lambda: 47 <= kept()["nameWidth"] <= 53, action="Drag the dashed line between the columns")
    # Beside its message: the outline of the name would trouble the reading.
    w.click((edge + 60, word("Hello", 250)[1]), "The tools of a name are there, and every name has an outline.", None, action="Press a name")
    w.desk.hand("to", *word(words["style.size"], 60))
    time.sleep(.25)
    w.begin("Turn the wheel over the size", "Every name is smaller.")
    w.respond(lambda: w.desk.hand("wheel", 0))
    w.check(lambda: 0 < kept().get("name", {}).get("size", 0) < 16)
    w.click(word(columns), "The looks open again.", None, action="Open the looks")
    x, y = word(columns, 60)
    w.desk.hand("to", x, y)
    w.begin("Turn the wheel", "The list goes on to the framed looks.")
    w.respond(lambda: w.desk.hand("wheel", 0))
    for _ in range(5):
        w.desk.hand("wheel", 0)
    w.check(None)
    retro = words["style.look.retro"]
    w.click(word(retro.split()[-1 if locale == "pt_BR" else 0], 60), "Each message is a window of the nineties, with the name as its title.",
            lambda: kept("look") == "retro", action=f"Pick {retro}")
    w.click((left + 40, top + 330), "The list closes and the tools stay.", None, action="Press beside the list")
    lock = words["floating.lock"]
    w.click((left + 385, top + 17), "The tools and the bar go away. The chat stays as it was made.", lambda: kept("locked"), action=f"Press {lock}")


def styling_pt(w):
    styling(w, "pt_BR")


def recovery(w):
    """Take only this fixture's server and web processes away. Verify a new load each time."""
    from floating import wait
    site = w.home / "site"
    site.mkdir()
    (site / "index.html").write_text(PAGE)
    class Server(ThreadingHTTPServer):
        def server_activate(self):
            pass
    server = Server(("127.0.0.1", 0), partial(Quiet, directory=site))
    w.stack.callback(server.server_close)
    w.bus()
    w.start()
    w.click("Floating", "The list offers a window.", "New window")
    w.expected += [*NOBODY_THERE, r"\[WARN\] Floating chat stopped and is opened again: .*",
                   r"\[ERROR\] \[floating_chat\] Offline: The page did not open\. Streamerz keeps trying\. .*"]
    make(w, "Offline", 3, "A web address can be entered.", ("Address", f"http://127.0.0.1:{server.server_port}/"))
    def state():
        return (w.ask("StreamerzFloatingChat", op="read", window="Offline")["window"] or {}).get("page")
    w.observe("The server is offline", "Loading fails and Streamerz says it will retry.", lambda: state() == "failed", 15)
    server.socket.listen()
    Thread(target=server.serve_forever, daemon=True).start()
    w.stack.callback(server.shutdown)
    w.observe("Start the server", "The page returns and the warning clears.", lambda: state() == "ready", 18)

    def descendant(parent, prefix):
        # One can end while it is looked at.
        with suppress(FileNotFoundError, ProcessLookupError):
            for child in Path(f"/proc/{parent}/task/{parent}/children").read_text().split():
                if Path(f"/proc/{child}/comm").read_text().strip().startswith(prefix):
                    return int(child)
                if found := descendant(child, prefix):
                    return found

    for name in ["WebKitWeb", "bwrap"]:
        old = wait(lambda: descendant(w.app.pid, name))
        assert os.getpgid(old) == w.app.pid
        os.kill(old, signal.SIGKILL)
        def back():
            new = descendant(w.app.pid, name)
            return new and new != old and state() == "ready"
        w.observe(f"Stop {name}", "The saved page comes back in a fresh process.", back, 18)
        time.sleep(1)
    sound(w)
    # Quit with the page still open. Walk.finish checks the entire private process group.


def make(w, name, downs, shown, value=None):
    """A new window by its name and what it shows, picked with the arrow keys."""
    w.click("New window", "The form asks for a name and what it shows.", "Name", role="Button")
    w.type("Name", name)
    w.click("Shows", "The kinds of window are offered.", None)
    w.begin(f"Pick the choice {downs} down", shown)
    w.respond(lambda: w.keys(*["Down"] * downs, "Return"), typed=True)
    w.check(None)
    if value:
        w.type(*value)
    w.click("OK", f"{name} is in the list and on the screen.", name, seconds=10)


def clock(w):
    """An overlay of Streamerz's own, made from an example."""
    w.click("Overlays", "The empty page offers ready-made examples.", "Examples")
    w.click("Examples", "Clock is selected with a description.", "Clock")
    w.click("Add", "The example is marked as added.", "Added")
    w.click("Close", "Clock is in the list.", lambda: not w.has("Examples that") and w.has("Clock"))


def kinds(w):
    w.bus()
    w.start()
    clock(w)
    w.observe("Start Streamerz", "Floating is in the sidebar.", "Floating")
    w.click("Floating", "An empty page says what these are and offers a new one.", "New window")
    make(w, "Goal", 2, "Only the text is asked, with its appearance and place.", ("Text", "Next goal: 50 subs"))
    make(w, "Gifts", 1, "The alerts to tick are there: follows, subs, gifts and more.")
    w.begin("Sam follows and sends a TikTok gift", "Both alerts are in the Gifts window, and the text did not change.")
    w.respond(lambda: [w.ask("FireTrigger", trigger=kind, args=dict(user="Sam", userName="sam", userId="23", giftName="Rose",
                                                               repeatCount=5, platform="tiktok")) for kind in (101, 41002)])
    w.check(None)
    make(w, "Time", 4, "The overlays there are can be picked, and Clock already is.")
    w.expected += NOBODY_THERE
    w.observe("Wait a moment", "The clock is in a window of its own, with the game behind it.",
              lambda: shown(w, "Time"), seconds=12)
    sound(w)
    w.click("Hide all", "The windows go away and stay in the list.", None)

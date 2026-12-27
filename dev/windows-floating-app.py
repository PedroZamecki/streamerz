#!/usr/bin/env python3
"""Floating windows as a person makes them, in Streamerz itself: names, what each mistake says, a page, the preview.

    python dev/windows-floating-app.py Streamerz.exe --out pictures

`dev/windows-floating.py --app` runs it too. The program needs the `dev-ui` feature. It starts with settings of its own
in a temporary folder and never touches the mouse or the keyboard: clicks and words go through the window's own input.
On Linux it opens a private desktop first.
"""
import argparse
from contextlib import ExitStack
from functools import partial
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
import json
import os
from pathlib import Path
import re
import shutil
import subprocess as sp
import sys
import tempfile
from threading import Thread
import time
import uuid

sys.path.append(str(Path(__file__).resolve().parent))
import harness
from floating_pages import KICK

WINDOWS = os.name == "nt"
# What a person can type or an action can send, the field that is wrong, and what it has to say.
MISTAKES = [
    (dict(name=""), "Name", "Enter"), (dict(content="web", url="twitch"), "Address", "Enter the address of a page"),
    (dict(content="web", url="https://bad host"), "Address", "Enter the address of a page"),
    (dict(content="web", url=""), "Address", "Enter the address of a page"),
    (dict(content="overlay", overlay=""), "Streamerz overlay", "Pick an overlay"), (dict(content="x"), "Shows", "Choose"),
    (dict(zoom=401), "Zoom", "Enter a whole number from 25 to 400"), (dict(width=3), "Width", "Enter a whole number from 160"),
    (dict(height="tall"), "Height", "Use the format"), (dict(opacity=101), "Opacity", "Enter a whole number from 0 to 100"),
    (dict(foreground="red"), "Text color", "Choose a color"), (dict(look="no"), "Style", "Choose default"),
    (dict(rules={"sub": {"seconds": 0}}), "Rules per alert", "Enter a whole number from 1 to 300"),
]


class Quiet(SimpleHTTPRequestHandler):
    def log_message(self, *_):
        pass


class App:
    def __init__(self, stack, exe, env, folder, out):
        self.out, self.step = out, 0
        home = folder / "streamerz"
        home.mkdir()
        harness.PORT = harness.free_port()
        name = "Streamerz test " + uuid.uuid4().hex
        (home / "streamerz.json").write_text(json.dumps(dict(
            instance_name=name, setup_completed=True, locale="en_US", theme="dark", updates="ignore", desktop_colors=False,
            start_hidden=False, websockets=dict(port=harness.PORT), http=dict(port=harness.free_port()))))
        env.update(STREAMERZ_DEV="1", STREAMERZ_DEV_PORT=str(harness.PORT), STREAMERZ_ADDONS=str(folder))
        self.log = folder / "log"
        with self.log.open("w") as log:
            self.app = sp.Popen([str(exe), "--config", str(home / "streamerz.json")], env=env, stdout=log, stderr=log)
        stack.callback(self.end)

        def connect():
            assert self.app.poll() is None, f"Streamerz ended: {self.log.read_text(errors='replace')[-2000:]}"
            try:
                return harness.Ws(expected_name=name)
            except OSError:
                return None
        self.ws = self.wait("it never answered", connect, 25)
        self.wait("its window never opened", lambda: self.ui("pageready") == "true", 25)

    def end(self):
        if self.app.poll() is None:
            self.app.terminate()
            self.app.wait(10)

    def wait(self, what, check, seconds=6):
        end = time.monotonic() + seconds
        while True:
            if found := check():
                return found
            if time.monotonic() > end:
                self.picture("failed")
                raise AssertionError(what)
            time.sleep(.05)

    def ask(self, request, **more):
        return self.ws.ask(dict(request=request, id="test", **more))

    def ui(self, do):
        return str(self.ask("StreamerzUi", do=do).get("result", ""))

    def floating(self, op, **more):
        answer = self.ask("StreamerzFloatingChat", op=op, **more)
        assert answer["status"] == "ok", answer
        return answer

    def on(self, label, part=False, role=""):
        """The middle of a control, once it can be used."""
        for entry in json.loads(self.ui("bounds " + label) or "[]"):
            if (part or entry["label"] == label) and entry["enabled"] and role in entry["role"]:
                return entry["x"] + entry["w"] / 2, entry["y"] + entry["h"] / 2

    def shown(self, words):
        return self.on(words, part=True)

    def still(self, label, role):
        """Its middle once it stopped moving: a dialog slides in, and slowly on a busy computer."""
        place = self.on(label, role=role)
        time.sleep(.1)
        return place if place == self.on(label, role=role) else None

    def click(self, label, role=""):
        x, y = self.wait(f"there is no {label}", lambda: self.still(label, role))
        self.ui(f"press {x} {y}")
        self.ui(f"release {x} {y}")
        time.sleep(.3)

    def type(self, label, words):
        self.click(label, "TextInput")
        self.ui("key ctrl-a")
        self.ui("type " + words)
        time.sleep(.2)

    def picture(self, name):
        self.step += 1
        time.sleep(.4)
        path = self.out / f"app-{self.step:02}-{name}.png"
        said = self.ui(f"shot {path.resolve()}")
        if "saved" not in said:
            print("no picture:", said)

    def make(self, name, address):
        self.click("New window", "Button")
        self.type("Name", name)
        self.click("Shows")
        for key in ("down", "down", "down", "enter"):
            self.ui("key " + key)
            time.sleep(.1)
        self.type("Address", address)


def journey(stack, exe, env, folder, out):
    site = folder / "site"
    site.mkdir()
    (site / "chat.html").write_text(KICK)
    server = ThreadingHTTPServer(("127.0.0.1", 0), partial(Quiet, directory=site))
    Thread(target=server.serve_forever, daemon=True).start()
    stack.callback(server.shutdown)
    page = f"http://127.0.0.1:{server.server_port}/chat.html"
    app = App(stack, exe, env, folder, out)

    def step(name):
        print("passed:", name, flush=True)

    def window(name):
        return next((w for w in app.floating("list")["windows"] if w["name"] == name), None)

    def loaded(name):
        assert not app.shown("The web engine is unavailable"), "WebView2 is missing: install it, then run this again"
        return (window(name)["window"] or {}).get("page") == "ready"

    app.ui("page Floating Windows")
    app.make("Chat", "https://bad host")
    app.click("OK", "Button")
    app.wait("the wrong address is not explained", lambda: app.shown("Enter the address of a page"))
    app.picture("wrong-address")
    assert not app.shown("Unexpected error") and not app.shown("Restart the application")
    assert app.on("Address"), "the form is gone"
    step("a wrong address is told at its field, and the form stays")

    app.type("Address", page)
    app.click("OK", "Button")
    app.wait("a window called Chat was not made", lambda: window("Chat") and not app.on("Cancel"))
    settings = window("Chat")["settings"]
    assert settings["transparent"] and settings["id"] not in ("chat", "Chat"), settings
    step("a window called Chat is made")

    app.make("Chat", page)
    app.click("OK", "Button")
    app.wait("the second one has no name of its own", lambda: window("Chat 2"))
    app.picture("two")
    app.floating("lock", window="Chat")
    assert window("Chat")["settings"]["locked"] and not window("Chat 2")["settings"]["locked"]
    app.floating("hide", window=window("Chat 2")["settings"]["id"])
    assert not window("Chat 2")["settings"]["enabled"] and window("Chat")["settings"]["enabled"]
    # An action from before windows had names of their own means the first chat.
    assert app.floating("read", window="chat")["settings"]["id"] == "chat"
    step("a second Chat is called Chat 2, and each is found by its name, its ID or the old one")

    for patch, field, words in MISTAKES:
        answer = app.ask("StreamerzFloatingChat", op="set", window="Chat", settings=patch)
        said = str(answer.get("error"))
        assert answer["status"] == "error" and said.startswith(field + ": ") and words in said, (patch, said)
        assert "nexpected" not in said and "Restart" not in said, said
    assert window("Chat")["settings"]["url"] == page, "a refused change was kept"
    step(f"{len(MISTAKES)} mistakes say which field and what to do")

    app.wait("the page did not open", lambda: loaded("Chat"), 25)
    app.picture("page")
    step("its page opens")

    app.click("Edit", "Button")
    app.wait("the form did not open", lambda: app.on("Address"))
    assert loaded("Chat"), "the page is gone while its form is open"
    app.picture("edit")
    app.click("Transparent background")
    time.sleep(1)
    app.click("Cancel", "Button")
    app.wait("the form did not close", lambda: not app.on("Cancel"))
    assert window("Chat")["settings"]["transparent"], "Cancel kept a change"
    step("a change in the form shows at once, and Cancel takes it back")

    for name in ("Chat", "Chat 2"):
        app.floating("delete", window=name)
    assert not window("Chat") and not window("Chat 2")
    app.picture("empty")
    app.click("Quit")
    app.app.wait(10)
    log = app.log.read_text(errors="replace")
    (out / "app.log").write_text(log)
    odd = [line for line in log.splitlines() if re.search(r"\[ERROR\]|CRITICAL|panicked|Unexpected error", line)]
    assert not odd, odd
    step("quits, with no error in its log")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("binary", type=Path)
    parser.add_argument("--out", type=Path, default=Path("pictures"))
    parser.add_argument("--desktop", default="x11", help="on Linux: hyprland, sway, scaled, x11 or composite")
    args = parser.parse_args()
    args.out.mkdir(parents=True, exist_ok=True)
    # The browser lets go of its files a little after it ends.
    with tempfile.TemporaryDirectory(prefix="streamerz-floating-", ignore_cleanup_errors=True) as folder, ExitStack() as stack:
        folder = Path(folder)
        if WINDOWS:
            env = dict(os.environ, APPDATA=str(folder), LOCALAPPDATA=str(folder), TEMP=str(folder), TMP=str(folder))
            env.pop("STREAMERZ_CONFIG", None)
            # Under a name and place of its own, so nothing takes it for an installed one.
            binary = Path(shutil.copy2(args.binary, folder / "Streamerz.exe"))
        else:
            from floating import private_desktop
            env, binary = private_desktop(stack, args.desktop, (1280, 900))[0], args.binary.resolve()
        journey(stack, binary, env, folder, args.out)
        print("Done")

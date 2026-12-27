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
        stack.callback(lambda: shutil.copyfile(self.log, self.out / "app.log"))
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
                if hasattr(self, "ws"):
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
        assert "saved" in said and path.is_file() and path.stat().st_size, f"no picture: {said}"

    def make(self, name, address):
        self.click("New window", "Button")
        self.type("Name", name)
        self.click("Shows")
        for key in ("down", "down", "down", "enter"):
            self.ui("key " + key)
            time.sleep(.1)
        self.type("Address", address)


def stop_webview(app, folder, renderer):
    """Stop only a WebView2 belonging to this run. Keep its handle open across the ownership check."""
    command = r"""
$ErrorActionPreference = "Stop"
$profile = Join-Path $env:TEST_DIR 'Streamerz WebView'
$root = [int]$env:TEST_ROOT
$renderer = $env:TEST_KIND -eq "renderer"
function Children($parent, $name) {
    Get-CimInstance Win32_Process -Filter "ParentProcessId=$parent AND Name='$name'"
}
foreach ($window in (Children $root 'Streamerz.exe')) {
    if ($window.ExecutablePath -ne (Join-Path $env:TEST_DIR 'Streamerz.exe')) { continue }
    if ($window.CommandLine -notmatch '--floating-chat') { continue }
    foreach ($browser in (Children $window.ProcessId 'msedgewebview2.exe')) {
        if (!$browser.CommandLine -or !$browser.CommandLine.Contains($profile)) { continue }
        if ($browser.CommandLine -match '--type=') { continue }
        $pages = if ($renderer) {
            Children $browser.ProcessId 'msedgewebview2.exe' | Where-Object { $_.CommandLine -match '--type=renderer\b' }
        } else { $browser }
        foreach ($page in $pages) {
            $proc = Get-Process -Id $page.ProcessId -ErrorAction SilentlyContinue
            if (!$proc) { continue }
            $null = $proc.Handle
            $check = Get-CimInstance Win32_Process -Filter "ProcessId=$($page.ProcessId)"
            if ($check.ParentProcessId -ne $page.ParentProcessId -or $check.CreationDate -ne $page.CreationDate) { continue }
            $proc.Kill()
            if (!$proc.WaitForExit(5000)) { throw "WebView2 did not exit" }
            exit 0
        }
    }
}
throw "No $env:TEST_KIND owned by the test app was found"
"""
    assert app.app.poll() is None
    env = dict(os.environ, TEST_DIR=str(folder), TEST_ROOT=str(app.app.pid), TEST_KIND="renderer" if renderer else "browser")
    sp.run(["powershell.exe", "-NoProfile", "-NonInteractive", "-Command", command], env=env, timeout=20, check=True)


def recovery(stack, app, folder, site, loaded):
    """Own the port from the start, but leave it offline until the app has noticed."""
    class Site(ThreadingHTTPServer):
        visits = 0

        def server_activate(self):
            pass

    class Page(Quiet):
        def do_GET(self):
            if self.path == "/chat.html":
                self.server.visits += 1
            super().do_GET()

        def end_headers(self):
            self.send_header("Cache-Control", "no-store")
            super().end_headers()

    server = Site(("127.0.0.1", 0), partial(Page, directory=site))
    stack.callback(server.server_close)
    app.floating("hide", window="Chat")
    app.wait("the page stayed open", lambda: not app.floating("read", window="Chat")["window"])
    url = f"http://127.0.0.1:{server.server_port}/chat.html"
    app.floating("set", window="Chat", settings=dict(url=url, enabled=True))

    def failed():
        return (app.floating("read", window="Chat")["window"] or {}).get("page") == "failed"

    app.wait("the offline page was never reported", failed, 30)
    app.picture("offline")
    server.socket.listen()
    Thread(target=server.serve_forever, daemon=True).start()
    stack.callback(server.shutdown)
    app.wait("no new load after the server came back", lambda: server.visits and loaded("Chat"), 30)
    app.picture("online")
    print("passed: close, reopen, offline, then back online without a click", flush=True)
    if WINDOWS:
        for kind in ("renderer", "browser"):
            visits = server.visits
            stop_webview(app, folder, kind == "renderer")
            app.wait(f"no new load after stopping the {kind}", lambda: server.visits > visits and loaded("Chat"), 30)
            app.picture(f"after-{kind}")
            print(f"passed: the page returns after its {kind} stops", flush=True)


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
    app.wait("the old address warning stayed", lambda: not app.shown("Enter the address of a page"))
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

    app.floating("delete", window="Chat 2")
    assert not window("Chat 2")
    recovery(stack, app, folder, site, loaded)
    app.click("Quit")
    app.app.wait(10)
    log = app.log.read_text(errors="replace")
    expected = "[ERROR] [floating_chat] Chat: The page did not open. Streamerz keeps trying. (Check the address and your connection.)"
    assert log.splitlines().count(expected) == 1, log[-1800:]
    log = log.replace(expected, "", 1)
    odd = [line for line in log.splitlines() if re.search(r"\[ERROR\]|CRITICAL|panicked|Unexpected error", line)]
    assert not odd, odd
    step("quits with a page open and only the expected offline error")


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
            env = dict(os.environ, HOME=str(folder), USERPROFILE=str(folder), APPDATA=str(folder),
                       LOCALAPPDATA=str(folder), TEMP=str(folder), TMP=str(folder))
            env.pop("STREAMERZ_CONFIG", None)
            # Under a name and place of its own, so nothing takes it for an installed one.
            binary = Path(shutil.copy2(args.binary, folder / "Streamerz.exe"))
        else:
            from floating import private_bus, private_desktop
            env, binary = private_desktop(stack, args.desktop, (1280, 900))[0], args.binary.resolve()
            private_bus(stack, env)
        journey(stack, binary, env, folder, args.out)
        print("Done")

#!/usr/bin/env python3
"""Offline test of the real app, Chat settings, request protocol, images and crash recovery."""
import argparse
import base64
import hashlib
from io import BytesIO
import json
import os
from pathlib import Path
import shutil
import signal
import socket
import subprocess as sp
import sys
import time
import uuid

from PIL import Image, ImageColor

sys.path.insert(0, str(Path(__file__).resolve().parent))
from floating import display, stop, wait, usage
from floating_lines import pictures
import harness


def seed(cache, folder):
    """Kick emotes already downloaded, made here: a moving one and a wide one."""
    cache.mkdir(parents=True, exist_ok=True)
    for number, path in zip((1, 2), pictures(folder)):
        name = hashlib.sha256(f"https://files.kick.com/emotes/{number}/fullsize".encode()).hexdigest()[:24]
        shutil.copy(path, cache / (name + Path(path).suffix))


SAID = [
    ("twitch", "Jo", "#0000ff", "moderator", "Just made it! What did I miss?"),
    ("kick", "Ari", "#6fe68d", "broadcaster", "One more round? [emote:1:Wave] [emote:2:Still] yes"),
    ("tiktok", "נועה", "#6acaff", "viewer", "שלום עולם, משחק טוב 7 פעמים היום"),
    ("twitch", "Maya", "#ff8686", "moderator", "@streamer that was so close 🎉 well played 👍🏽"),
    ("twitch", "a_name_as_long_as_they_can_get", "#bd9bff", "viewer", "This is my favourite map. Take the path on the left after the bridge, then straight on until the tower."),
    ("kick", "Yuki", "#ff9d5c", "viewer", "こんにちは！今日の配信も楽しみにしています"),
    ("twitch", "Lea", "#ffd75c", "vip", "\x01ACTION waves at everyone\x01"),
]


def fails(args, how):
    """The window ends at a picture each time it draws it: it comes back without it, and the log says why."""
    with display("x11") as env:
        with socket.socket() as probe:
            probe.bind(("127.0.0.1", 0))
            harness.PORT = probe.getsockname()[1]
        name = "floating-" + uuid.uuid4().hex
        emote = hashlib.sha256(b"https://files.kick.com/emotes/1/fullsize").hexdigest()[:24]
        cfg = Path(env["HOME"]) / "fixture.json"
        cfg.write_text(json.dumps({"locale": "en_US", "instance_name": name, "setup_completed": True, "updates": "ignore",
                                   "websockets": {"port": harness.PORT}}))
        env.update(TMPDIR=env["HOME"], STREAMERZ_DEV="1", STREAMERZ_DEV_PORT=str(harness.PORT), STREAMERZ_FAIL_AT=f"{how}:{emote}")
        log = Path(env["HOME"]) / "app.log"
        app = sp.Popen([args.bin, "--config", cfg], env=env, stdout=log.open("w"), stderr=sp.STDOUT)
        try:
            def connect():
                assert app.poll() is None, "the dev instance exited"
                try:
                    return harness.Ws(expected_name=name)
                except ConnectionRefusedError:
                    return None
            ws = wait(connect, 35)
            seed(next(p.parent for p in Path(env["HOME"]).rglob("streamerz.json")) / "cache" / "img", env["HOME"])

            def request(kind, **more):
                r = ws.ask(dict(request=kind, id="fails", **more))
                assert r["status"] == "ok", r
                return r

            said = lambda: log.read_text(errors="replace").count("Floating chat stopped")
            request("StreamerzFloatingChat", op="set", settings=dict(enabled=True, locked=True, seconds=60))
            wait(lambda: request("StreamerzFloatingChat", op="read")["window"])
            request("InjectChat", platform="kick", user="Ari", userId="1", role="viewer", text="Look [emote:1:Wave] here")
            # Without a word it takes one more time to know what it was.
            ends = 1 if how == "panic" else 2
            wait(lambda: said() == ends, 15)

            def lit():
                shot = request("StreamerzFloatingChat", op="shot")["inlineImage"]["data"]
                return Image.open(BytesIO(base64.b64decode(shot))).convert("RGBA").getbbox()
            wait(lambda: request("StreamerzFloatingChat", op="read")["window"], 15)
            wait(lit, 10)
            time.sleep(1)
            text = log.read_text(errors="replace")
            assert said() == ends and f"picture {emote}" in text and "left out" in text, text[-3000:]
            ws.s.close()
            print(f"{how}: back with its message after {ends}, and the log says why")
        finally:
            stop(app)


def beside(args, request, floating, picture, ui):
    """The same lines on the Chat page and in the floating chat, in one picture to look at."""
    for platform, user, color, role, text in SAID:
        request("InjectChat", platform=platform, user=user, userId=user, role=role, text=text, args={"color": color})
    floating("set", locked=True, width=560, height=480, opacity=100, timestamps=True, textSize=13)
    for platform in ("twitch", "youtube", "kick", "tiktok"):
        request("SimulateChatConnection", platform=platform, connected=True)
    ui("resize 620 700")
    time.sleep(1)
    page = args.out.resolve() / "page.png"
    ui(f"shot {page}")
    page = Image.open(page).convert("RGB")
    chat = picture()
    both = Image.new("RGB", (page.width + chat.width + 20, max(page.height, chat.height)), ImageColor.getrgb("#09090b"))
    both.paste(page)
    both.paste(chat, (page.width + 20, both.height - chat.height), chat)
    both.save(args.out / f"beside-{args.locale}.png")
    floating("set", width=320, height=240, opacity=78, timestamps=False, textSize=16)


def run(args):
    with display("x11") as env:
        with socket.socket() as probe:
            probe.bind(("127.0.0.1", 0))
            harness.PORT = probe.getsockname()[1]
        name = "floating-" + uuid.uuid4().hex
        cfg = Path(env["HOME"]) / "fixture.json"
        cfg.write_text(json.dumps({"locale": args.locale, "instance_name": name, "theme": "dark",
                                   "setup_completed": True, "updates": "ignore", "desktop_colors": False,
                                   "window": {"chat": {"saveHistory": True}, "chatNoHoverPause": True},
                                   "twitch": {"broadcaster": {"userId": "1", "login": "streamer", "displayName": "Streamer",
                                                              "token": {"accessToken": "fake", "expiresAt": 4102444800}}},
                                   "websockets": {"port": harness.PORT}}))
        env.update(TMPDIR=env["HOME"], STREAMERZ_DEV="1", STREAMERZ_DEV_PORT=str(harness.PORT))
        if args.compare:
            env["STREAMERZ_FLOAT_COMPARE"] = "1"
        args.out.mkdir(parents=True, exist_ok=True)
        with (args.out / "app.log").open("w") as log:
            app = sp.Popen([args.bin, "--config", cfg], env=env, stdout=log, stderr=log)
        try:
            def connect():
                assert app.poll() is None, "the dev instance exited"
                try:
                    return harness.Ws(expected_name=name)
                except ConnectionRefusedError:
                    return None
            ws = wait(connect, 35)
            own = next(p.parent for p in Path(env["HOME"]).rglob("streamerz.json"))
            seed(own / "cache" / "img", env["HOME"])

            def request(kind, **args):
                r = ws.ask(dict(request=kind, id="floating", **args))
                assert r["status"] == "ok", r
                return r

            def child(flag=b"--floating-chat"):
                ids = Path(f"/proc/{app.pid}/task/{app.pid}/children").read_text().split()
                for pid in ids:
                    try:
                        if flag in Path(f"/proc/{pid}/cmdline").read_bytes().split(b"\0"):
                            return int(pid)
                    except FileNotFoundError:
                        pass
                return None

            def floating(op="read", **options):
                return request("StreamerzFloatingChat", op=op, settings=options)

            def picture():
                data = floating("shot")["inlineImage"]["data"]
                return Image.open(BytesIO(base64.b64decode(data))).convert("RGBA")

            def ui(command):
                return request("StreamerzUi", do=command)["result"]

            def click(label, min_width=0):
                button = wait(lambda: next((item for item in json.loads(ui("bounds " + label))
                                            if item["label"] == label and item["w"] >= min_width), None))
                x = round(button["x"] + button["w"] / 2)
                y = round(button["y"] + button["h"] / 2)
                ui(f"click {x} {y}")

            def inject(text):
                request("InjectChat", platform="twitch", user="Sam", userId="23", role="viewer", text=text)
                time.sleep(.18)

            def report(label, pid):
                rss, own, *_ = usage(pid)
                print(f"{label}: RSS {rss:.1f} MiB, own {own:.1f} MiB", flush=True)
            assert not floating()["settings"]["enabled"] and child() is None
            if args.compare:
                main = wait(lambda: child(b"--frontend"), 35)
                wait(lambda: ui("windows"), 20)
                ui("page Chat")
                wait(lambda: ui("pageready") == "true")
                time.sleep(2)
                report("main only", main)
                assert ui("floating-proof") == "ok"
                time.sleep(2)
                report("main with GPUI chat", main)
                assert ui("floating-only") == "ok"
                time.sleep(3)
                assert child(b"--frontend") == main
                report("GPUI chat after main closes", main)
                return
            floating("set", enabled=True, locked=True, hideCommands=True, seconds=60, keyCode=76, modifierMask=3)
            wait(lambda: floating()["window"])
            pid = wait(child)
            time.sleep(.35)
            assert picture().getbbox() is None
            inject("!ignored")
            assert picture().getbbox() is None
            inject("Test message")
            wait(lambda: picture().getbbox())
            sp.run(["xdotool", "key", "ctrl+shift+l"], env=env, check=True, timeout=5)
            wait(lambda: not floating()["settings"]["locked"])
            floating("move", x=75, y=80, width=320, height=240)
            wait(lambda: picture().size == (320, 240))
            os.kill(pid, signal.SIGKILL)
            inject("Said while it was gone")
            wait(lambda: child() not in (None, pid), 15)
            wait(lambda: floating()["window"])
            assert picture().size == (320, 240)
            # What was on the screen comes back with it, what was said meanwhile too, and a line hidden until now once it may show.
            floating("lock")
            tall = wait(lambda: (box := picture().getbbox()) and box[1] > 60 and box)
            assert tall[3] - tall[1] > 34, f"not both lines came back: {tall}"
            floating("set", hideCommands=False)
            wait(lambda: picture().getbbox()[1] < tall[1])
            wait(lambda: ui("windows"), 20)
            ui("page Chat")
            wait(lambda: ui("pageready") == "true")
            beside(args, request, floating, picture, ui)
            strings = json.loads((Path(__file__).resolve().parents[1] / "assets" / "locales" / f"{args.locale}.json").read_text())
            click(strings["floating.title"])
            time.sleep(.75)
            for w, h in [(960, 620), (540, 535)]:
                ui(f"resize {w} {h}")
                time.sleep(.6)
                path = args.out.resolve() / f"settings-{args.locale}-{w}.png"
                print(ui(f"shot {path}"), flush=True)
                assert path.is_file()
                assert json.loads(ui("overflow")) == [], ui("overflow")
                text = strings["floating.enabled"]
                assert any(item["label"] == text for item in json.loads(ui("bounds " + text))), "missing settings"
            main = wait(lambda: child(b"--frontend"))
            report("main window", main)
            click(strings["dialogs.close"], 32)
            time.sleep(.4)
            floating("lock")
            overlay = child()
            # A message view, an alert filter and a text panel do not share positions or shortcuts.
            def panel(op, name, **fields):
                return request("StreamerzFloatingChat", op=op, window=name, **fields)

            for name, opts in [("Gifts", dict(content="events", kinds="gift", twitch=False)),
                               ("Goal", dict(content="text", template="Next goal: 50", width=220, height=120))]:
                request("StreamerzFloatingChat", op="new", name=name, settings=dict(locked=True, **opts))
                wait(lambda: panel("read", name)["window"])
            assert len(floating("list")["windows"]) == 3
            wait(lambda: Image.open(BytesIO(base64.b64decode(panel("shot", "Goal")["inlineImage"]["data"]))).getbbox())
            assert panel("read", "Goal")["settings"]["width"] == 220
            assert floating()["settings"]["width"] == 320
            ui("page Floating Windows")
            wait(lambda: ui("pageready") == "true")
            for w in (960, 540):
                ui(f"resize {w} 620")
                time.sleep(.45)
                path = args.out.resolve() / f"windows-{args.locale}-{w}.png"
                print(ui(f"shot {path}"), flush=True)
                assert path.is_file() and not json.loads(ui("overflow")), ui("overflow")
            click(strings["windows.new"])
            time.sleep(.45)
            assert json.loads(ui("bounds " + strings["windows.name"])), "no new window form"
            ui("key escape")
            for name in ("Gifts", "Goal"):
                panel("delete", name)
            ui("page Chat")
            wait(lambda: ui("pageready") == "true")
            assert child() == overlay
            click(strings["btn.hide"])
            wait(lambda: child(b"--frontend") is None)
            assert child() == overlay
            inject("After closing the window")
            wait(lambda: picture().getbbox())
            report("floating chat with main window closed", overlay)
            # Its own close button turns it off, as the switch does.
            floating("unlock")
            time.sleep(.3)
            quiet = len((args.out / "app.log").read_text(errors="replace"))
            sp.run(["xdotool", "mousemove", str(75 + 320 - 17), str(80 + 17), "click", "1"], env=env, check=True, timeout=5)
            wait(lambda: child() is None)
            assert not floating()["settings"]["enabled"]
            time.sleep(2.2)
            # Closed on purpose: nothing went wrong, so nothing is said.
            said = (args.out / "app.log").read_text(errors="replace")[quiet:]
            assert "ERROR" not in said and "WARN" not in said, said
            report("hidden after both windows closed", app.pid)
            before = usage(app.pid)[2]
            time.sleep(5)
            print(f"hidden CPU: {(usage(app.pid)[2] - before) * 20:.2f}%")
            assert child() is None
            ws.s.close()
            print("off, show, filter, screenshot, hotkey, move, restart, UI and hide passed")
        finally:
            stop(app)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bin", type=Path, default=Path("target/fast/Streamerz"))
    parser.add_argument("--out", type=Path, default=Path("target/floating"))
    parser.add_argument("--locale", default="en_US")
    parser.add_argument("--compare", action="store_true", help="measure a second GPUI window in the same process")
    options = parser.parse_args()
    # Without the network: nothing here may ask another computer for anything.
    if "STREAMERZ_OFFLINE" not in os.environ:
        os.environ["STREAMERZ_OFFLINE"] = "1"
        os.execvp("unshare", ["unshare", "--map-current-user", "--net", "--keep-caps", "sh", "-c",
                              'ip link set lo up && exec "$0" "$@"', sys.executable, "-P", *sys.argv])
    if not options.compare:
        fails(options, "panic")
        fails(options, "abort")
    run(options)

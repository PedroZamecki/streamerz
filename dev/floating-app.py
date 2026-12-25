#!/usr/bin/env python3
"""Offline test of the real app, Chat settings, request protocol, images and crash recovery."""
import argparse
import base64
from io import BytesIO
import json
import os
from pathlib import Path
import signal
import socket
import subprocess as sp
import sys
import time
import uuid

from PIL import Image

sys.path.insert(0, str(Path(__file__).resolve().parent))
from floating import display, stop, wait, usage
import harness


def run(args):
    with display("x11") as env:
        with socket.socket() as probe:
            probe.bind(("127.0.0.1", 0))
            harness.PORT = probe.getsockname()[1]
        name = "floating-" + uuid.uuid4().hex
        cfg = Path(env["HOME"]) / "fixture.json"
        cfg.write_text(json.dumps({"locale": args.locale, "instance_name": name, "theme": "dark",
                                   "setup_completed": True, "updates": "ignore", "desktop_colors": False,
                                   "websockets": {"port": harness.PORT}}))
        env.update(STREAMERZ_DEV="1", STREAMERZ_DEV_PORT=str(harness.PORT))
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
            wait(lambda: child() not in (None, pid), 15)
            wait(lambda: floating()["window"])
            assert picture().size == (320, 240)
            wait(lambda: ui("windows"), 20)
            ui("page Chat")
            wait(lambda: ui("pageready") == "true")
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
            click(strings["btn.hide"])
            wait(lambda: child(b"--frontend") is None)
            assert child() == overlay
            inject("After closing the window")
            wait(lambda: picture().getbbox())
            report("floating chat with main window closed", overlay)
            floating("hide")
            wait(lambda: child() is None)
            assert not floating()["settings"]["enabled"]
            time.sleep(2.2)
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
    run(parser.parse_args())

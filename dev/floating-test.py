#!/usr/bin/env python3
"""Real windows and real pixels on private Xvfb and headless Sway. Needs the dev-ui build."""
import argparse
from contextlib import ExitStack
from io import BytesIO
import json
import os
from pathlib import Path
import subprocess as sp
import sys
import threading
import time

from PIL import Image, ImageChops

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
from floating import display, Surface, stop, wait


def check(kind, args):
    with ExitStack() as stack:
        env = stack.enter_context(display(kind))
        env.update(GTK_A11Y="none", GSK_RENDERER="cairo", GDK_BACKEND="wayland" if kind == "wayland" else "x11")
        tmp = Path(env["HOME"])

        def run(*command):
            return sp.check_output(command, env=env, timeout=5)

        def start(*command):
            p = sp.Popen(command, stdin=sp.PIPE, stdout=sp.PIPE, text=True, env=env)
            stack.callback(stop, p)
            messages = []

            def read():
                for line in p.stdout:
                    messages.append(line.strip())
            threading.Thread(target=read, daemon=True).start()

            def send():
                p.stdin.write("\n")
                p.stdin.flush()
            return messages, send, lambda: stop(p)

        if kind == "wayland":
            cargo = Path(os.environ.get("CARGO_HOME", Path.home() / ".cargo"))
            xml = next(cargo.glob("registry/src/*/wayland-protocols-wlr-*/wlr-protocols/unstable/wlr-virtual-pointer-unstable-v1.xml"))
            run("wayland-scanner", "client-header", xml, tmp / "pointer.h")
            run("wayland-scanner", "private-code", xml, tmp / "pointer.c")
            run("cc", HERE / "floating-pointer.c", tmp / "pointer.c", "-I", tmp, "-o", tmp / "pointer", "-lwayland-client")
            env["STREAMERZ_PRIVATE_SWAY"] = "1"
            ready, _, _ = start(tmp / "pointer")
            wait(lambda: ready)
        if kind == "composite":
            comp = str(tmp / "compositor")
            run("cc", HERE / "floating-compositor.c", "-o", comp, "-lX11", "-lXcomposite", "-lXfixes", "-lXrender")
            env["STREAMERZ_PRIVATE_XVFB"] = "1"
            paints, paint, shutdown = start(comp)
            wait(lambda: paints)
        scene = tmp / "scene"
        scene.write_text("bright")
        events, refresh, _ = start(sys.executable, "-P", HERE / "floating-game.py", scene)
        wait(lambda: "draw bright" in events)

        def sway(*args):
            return run("swaymsg", "-q", *args)

        if kind != "wayland":
            game = run("xdotool", "search", "--name", "Streamerz test scene").decode().splitlines()[-1]
            run("xdotool", "windowfocus", game)

        def focused():
            if kind != "wayland":
                return run("xdotool", "getwindowfocus", "-f").decode().strip() == game

            def active(node):
                return (node["focused"] and node.get("name") == "Streamerz test scene"
                        or any(active(child) for child in node["nodes"] + node["floating_nodes"]))
            return active(json.loads(run("swaymsg", "-t", "get_tree")))

        def screenshot():
            if kind == "composite":
                n = len(paints)
                paint()
                wait(lambda: len(paints) > n)
            data = run("grim", "-") if kind == "wayland" else run("import", "-window", "root", "png:-")
            return Image.open(BytesIO(data)).convert("RGB")

        def click(x, y):
            if kind == "wayland":
                sway("seat", "seat0", "cursor", "set", str(x), str(y))
                for act in ["press", "release"]:
                    sway("seat", "seat0", "cursor", act, "button1")
                sway("seat", "seat0", "cursor", "set", "800", "600")
            else:
                run("xdotool", "mousemove", str(x), str(y), "click", "1", "mousemove", "800", "600")

        wait(focused)
        click(250, 490)
        wait(lambda: events.count("click") == 1)
        base = screenshot()
        assert base.getpixel((250, 490))[0] > 220, base.getpixel((250, 490))
        if args.fixture:
            print(kind, "scene, capture, focus and click passed", flush=True)
            return
        chat = Surface(args.bin, env)
        stack.callback(chat.close)

        def send(**fields):
            count = len(chat.frames)
            chat.send(**fields)
            wait(lambda: len(chat.frames) > count)
            time.sleep(.10)

        options = dict(x=32, y=32, width=400, height=480, locked=True, seconds=2, opacity=75)
        send(settings=options, title="Floating chat", lockLabel="Lock")
        assert focused()
        assert chat.events[0]["backend"] == ("wayland" if kind == "wayland" else "x11")
        if kind != "wayland":
            assert chat.events[0]["composite"] == (kind == "composite")
        send(line={"text": "Click through this message", "user": "Sam", "platform": "twitch"})
        box = (32, 472, 432, 512)

        def visible():
            image = screenshot()
            return image if ImageChops.difference(image.crop(box), base.crop(box)).getbbox() else None

        before = wait(visible, 1.5)
        assert before.getpixel((55, 88)) == base.getpixel((55, 88)), "background hidden"
        sample = before.getpixel((420, 495))[0]
        if kind != "x11":
            assert 35 < sample < 180, ("per-pixel alpha", sample)
        click(250, 490)
        wait(lambda: events.count("click") == 2)
        assert focused()
        middle = len(chat.frames)
        wait(lambda: len(chat.frames) > middle, 4)
        time.sleep(.42)
        assert not ImageChops.difference(screenshot().crop(box), base.crop(box)).getbbox(), "stale message"
        quiet = len(chat.frames)
        time.sleep(.7)
        assert quiet == len(chat.frames), "redrew with nothing happening"
        options.update(locked=False, seconds=300)
        send(settings=options, title="Floating chat", lockLabel="Lock")
        click(130, 47)
        time.sleep(.12)
        assert events.count("click") == 2, "unlocked header ignored click"
        assert focused(), "stole focus"
        click(396, 47)
        wait(lambda: any(e.get("lock") for e in chat.events))
        if args.out and kind == "wayland":
            gallery(args.out, send, scene, refresh, screenshot, options)
        if kind == "composite":
            shutdown()
            wait(lambda: chat.events[-1].get("composite") is False)
            paints, paint, shutdown = start(comp)
            wait(lambda: paints and chat.events[-1].get("composite") is True)
            assert focused()
        if kind == "wayland":
            sway("create_output")
            wait(lambda: len(chat.events[-1].get("screens", [])) == 2)
            options.update(screen="HEADLESS-2", x=2500, y=1800, locked=False)
            send(settings=options, title="Floating chat", lockLabel="Lock")
            sway("output", "HEADLESS-2", "unplug")
            wait(lambda: chat.events[-1].get("screens") == ["HEADLESS-1"])
            sway("output", "HEADLESS-1", "resolution", "640x480")
            wait(lambda: screenshot().size == (640, 480))
            time.sleep(.2)
            # Right aligned on the smaller remaining output. The lock button must still work.
            n = sum(1 for e in chat.events if e.get("lock"))
            click(604, 14)
            wait(lambda: sum(1 for e in chat.events if e.get("lock")) > n)
        print(kind, "alpha, stacking, focus, input, fade and idle passed", flush=True)


def gallery(out, send, scene, refresh, screenshot, options):
    out.mkdir(parents=True, exist_ok=True)
    for name, platform, color, text in [
        ("Jo", "twitch", "#bd9bff", "Just made it! What did I miss?"),
        ("Maya", "youtube", "#ff8686", "That was so close"),
        ("Ari", "kick", "#6fe68d", "One more round?"),
        ("Kai", "tiktok", "#6acaff", "Count me in"),
        ("Jo", "twitch", "#bd9bff", "This is my favorite map. Take the path on the left after the bridge."),
        ("Maya", "youtube", "#ff8686", "Good luck!"),
    ]:
        send(line=dict(user=name, text=text, platform=platform, color=color, time="18:25",
                       badges=[{"art": "kick-moderator"}] if platform == "kick" else []))
    send(line=dict(user="Ari", platform="kick", event="Gifted 5 subscriptions", accent="#6fe68d", color="#6fe68d"))
    for background in ("bright", "dark", "busy"):
        scene.write_text(background)
        refresh()
        time.sleep(.18)
        for look in ("default", "compact", "bubble"):
            for mode in ("locked", "unlocked"):
                options.update(look=look, locked=mode == "locked")
                send(settings=options, title="Floating chat", lockLabel="Lock")
                target = out / f"{background}-{look}-{mode}.png"
                screenshot().crop((0, 0, 480, 560)).save(target)
                print(target.resolve(), flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bin", type=Path, default=Path("target/fast/Streamerz"))
    parser.add_argument("--out", type=Path)
    parser.add_argument("--fixture", action="store_true")
    parser.add_argument("--only", choices=["x11", "composite", "wayland"])
    args = parser.parse_args()
    for kind in ([args.only] if args.only else ["x11", "composite", "wayland"]):
        check(kind, args)

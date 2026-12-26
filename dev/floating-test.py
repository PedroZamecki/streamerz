#!/usr/bin/env python3
"""The floating chat's window on private displays: real windows, real pixels, no person and no desktop in use.

  python3 -P dev/floating-test.py                       every display at once, with target/fast/Streamerz
  python3 -P dev/floating-test.py --bin PROGRAM --only composite
  python3 -P dev/floating-test.py --out FOLDER          and keep pictures of every look

PROGRAM is a build with --features dev-ui, or the small one of `cargo build --profile fast -p streamerz-floating
--example floating --features streamerz-floating/test-support` (target/fast/examples/floating).
dev/windows-floating.py makes the same checks on Windows.
"""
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

from PIL import Image, ImageChops, ImageGrab

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
from floating import display, Surface, stop, wait
from floating_lines import emote, LINES

W, H = 960, 640
# x11: nothing blends windows. composite: something does. scaled: a screen at 150%.
KINDS = ["x11", "composite", "wayland", "scaled"]


class Desk:
    """A display with a game on it, and hands and eyes for it."""

    def __init__(self, kind, stack):
        self.kind, self.stack = kind, stack
        self.wayland = kind in ("wayland", "scaled")
        self.scale = 1.5 if kind == "scaled" else 1
        self.env = stack.enter_context(display("wayland" if self.wayland else "x11"))
        self.env.update(GTK_A11Y="none", GSK_RENDERER="cairo", GDK_BACKEND="wayland" if self.wayland else "x11")
        self.tmp = Path(self.env["HOME"])
        if self.scale != 1:
            self.sway("output", "HEADLESS-1", "resolution", f"{int(W * self.scale)}x{int(H * self.scale)}", "scale", str(self.scale))
        if self.wayland:
            cargo = Path(os.environ.get("CARGO_HOME", Path.home() / ".cargo"))
            xml = next(cargo.glob("registry/src/*/wayland-protocols-wlr-*/wlr-protocols/unstable/wlr-virtual-pointer-unstable-v1.xml"))
            self.run("wayland-scanner", "client-header", xml, self.tmp / "pointer.h")
            self.run("wayland-scanner", "private-code", xml, self.tmp / "pointer.c")
            self.run("cc", HERE / "floating-pointer.c", self.tmp / "pointer.c", "-I", self.tmp, "-o", self.tmp / "pointer", "-lwayland-client", "-lm")
            self.env["STREAMERZ_PRIVATE_SWAY"] = "1"
            self.mouse, self.mouse_say, _ = self.start(self.tmp / "pointer", str(W), str(H))
            wait(lambda: self.mouse)
        if kind == "composite":
            self.run("cc", HERE / "floating-compositor.c", "-o", self.tmp / "compositor", "-lX11", "-lXcomposite", "-lXfixes", "-lXrender")
            self.env["STREAMERZ_PRIVATE_XVFB"] = "1"
            self.compose()
        self.log = self.tmp / "chat.log"
        self.scene = self.tmp / "scene"
        self.scene.write_text("bright")
        self.events, self.refresh, _ = self.start(sys.executable, "-P", HERE / "floating-game.py", self.scene)
        wait(lambda: "draw bright" in self.events)
        if not self.wayland:
            self.game = self.run("xdotool", "search", "--name", "Streamerz test scene").decode().splitlines()[-1]
            self.run("xdotool", "windowfocus", self.game)
        wait(self.focused)

    def compose(self):
        self.paints, self.paint, self.decompose = self.start(self.tmp / "compositor")
        wait(lambda: self.paints)

    def run(self, *command):
        return sp.check_output([str(c) for c in command], env=self.env, timeout=8)

    def sway(self, *args):
        return self.run("swaymsg", "-q", *args)

    def start(self, *command):
        p = sp.Popen([str(c) for c in command], stdin=sp.PIPE, stdout=sp.PIPE, text=True, env=self.env)
        self.stack.callback(stop, p)
        said = []

        def read():
            for line in p.stdout:
                said.append(line.strip())
        threading.Thread(target=read, daemon=True).start()

        def say(line=""):
            p.stdin.write(line + "\n")
            p.stdin.flush()
        return said, say, lambda: stop(p)

    def focused(self):
        """The game has the keyboard."""
        if not self.wayland:
            return self.run("xdotool", "getwindowfocus", "-f").decode().strip() == self.game

        def active(node):
            return (node["focused"] and node.get("name") == "Streamerz test scene"
                    or any(active(child) for child in node["nodes"] + node["floating_nodes"]))
        return active(json.loads(self.run("swaymsg", "-t", "get_tree")))

    def look(self):
        """What the screen shows, in points."""
        if self.kind == "composite":
            n = len(self.paints)
            self.paint()
            wait(lambda: len(self.paints) > n)
        if self.wayland:
            image = Image.open(BytesIO(self.run("grim", "-t", "ppm", "-"))).convert("RGB")
        else:
            image = ImageGrab.grab(xdisplay=self.env["DISPLAY"]).convert("RGB")
        return image if self.scale == 1 or image.size == (W, H) else image.resize((W, H), Image.Resampling.BOX)

    def settled(self):
        """The screen once it has stopped changing."""
        image = self.look()
        while True:
            time.sleep(.1)
            last, image = image, self.look()
            if same(last, image, (0, 0, *image.size)):
                return image

    def hand(self, *what):
        if self.wayland:
            n = len(self.mouse)
            self.mouse_say(" ".join(map(str, what)))
            return wait(lambda: len(self.mouse) > n)
        name, *at = what
        self.run("xdotool", *{"to": ["mousemove"], "by": ["mousemove_relative", "--"],
                              "down": ["mousedown", "1"], "up": ["mouseup", "1"]}[name], *map(str, at))

    def click(self, x, y):
        self.hand("to", x, y)
        self.hand("down")
        self.hand("up")
        self.hand("to", 800, 600)

    def kill(self):
        os.kill(int(self.env["STREAMERZ_DISPLAY_PID"]), 9)

    def clicks(self):
        return self.events.count("click")

    def shown(self):
        """Whether the chat's window is on the screen at all."""
        if self.wayland:
            # Sway doesn't tell: what the chat asked of it does.
            asked = self.log.read_text().rpartition(".get_layer_surface(")
            return bool(asked[1]) and "zwlr_layer_surface_v1" not in "".join(
                line for line in asked[2].splitlines() if line.endswith(".destroy()"))
        found = sp.run(["xdotool", "search", "--onlyvisible", "--name", "^Streamerz Chat$"], env=self.env, capture_output=True, text=True)
        return bool(found.stdout.strip())


def same(a, b, box):
    return not ImageChops.difference(a.crop(box), b.crop(box)).getbbox()


def check(kind, args):
    with ExitStack() as stack:
        desk = Desk(kind, stack)
        base = desk.settled()
        desk.click(250, 490)
        wait(lambda: desk.clicks() == 1)
        log = stack.enter_context(desk.log.open("w"))
        chat = Surface(args.bin, {**desk.env, "WAYLAND_DEBUG": "1"} if desk.wayland else desk.env, log=log)
        stack.push(lambda failed, *_: failed and print(desk.log.read_text()[-1500:]))
        stack.callback(chat.close)
        options = dict(x=32, y=32, width=400, height=480, locked=True, seconds=2, opacity=75)
        panel, last = (32, 32, 432, 512), (32, 484, 432, 512)

        def tell(**changes):
            options.update(changes)
            chat.send(settings=options, title="Floating chat", lockLabel="Lock")

        def until(what, check, seconds=3):
            """The picture of the screen once it passes `check`."""
            end = time.monotonic() + seconds
            while True:
                image = desk.look()
                if check(image):
                    return image
                if time.monotonic() > end:
                    image.save(f"/tmp/floating-{kind}.png")
                    raise AssertionError(f"{kind}: {what} (see /tmp/floating-{kind}.png)")

        def at(image, x, y):
            return image.getpixel((x, y))

        tell()
        wait(lambda: chat.events)
        assert chat.events[0]["backend"] == ("wayland" if desk.wayland else "x11")
        if not desk.wayland:
            assert chat.events[0]["composite"] == (kind == "composite")
        time.sleep(.2)
        assert not desk.shown(), "an empty window is on the screen"

        # See-through where nothing is, and a line the game shows through.
        chat.send(line={"text": "Click through this message", "user": "Sam", "platform": "twitch"})
        image = until("no line came", lambda image: not same(image, base, last))
        assert same(image, base, (32, 32, 432, 470)), "something hides the game above the line"
        shade = at(image, 425, 498)[0]
        assert (30 < shade < 180) if kind != "x11" else shade < 60, f"how much shows through: {shade}"
        assert desk.shown(), "no window"
        assert desk.focused(), "it took the keyboard"
        # A click there reaches the game.
        desk.click(250, 498)
        wait(lambda: desk.clicks() == 2)
        # It fades away, the window goes, and then nothing is drawn.
        until("the line stayed", lambda image: same(image, base, panel), 6)
        wait(lambda: not desk.shown(), 2)
        faded = len(chat.frames)
        assert 6 <= faded <= 11, f"{faded} frames for one line that came and went"
        time.sleep(1)
        assert len(chat.frames) == faded, "drew with nothing to show"

        # A flood is drawn in batches.
        started = time.monotonic()
        for n in range(400):
            chat.send(line={"text": f"Message number {n}", "user": "Sam", "platform": "kick"})
            time.sleep(.001)
        wait(lambda: len(chat.frames) > faded)
        time.sleep(.1)
        most = (time.monotonic() - started) / .03 + 2
        assert len(chat.frames) - faded <= most, f"{len(chat.frames) - faded} frames, at most {most:.0f}"

        # A moving emote draws its few pixels at its own pace.
        tell(seconds=300)
        chat.send(clear=True, line=emote(desk.tmp))
        time.sleep(.3)
        n, drawn = len(chat.frames), []
        time.sleep(1)
        drawn = [frame["drawn"] for frame in chat.said[n:]]
        assert 7 <= len(drawn) <= 12, f"{len(drawn)} frames of a 10 a second emote"
        assert max(drawn) < 45 * 45 * desk.scale ** 2, drawn
        chat.send(clear=True)

        # Unlocked it takes the mouse and never the keyboard. Locked again, all of that is gone.
        before = desk.clicks()
        chat.send(line={"text": "Now locked and unlocked", "user": "Sam", "platform": "twitch"})
        until("no line came", lambda image: not same(image, base, last))
        line = desk.settled()
        for _ in range(3):
            tell(locked=False)
            until("the bar isn't there", lambda image: max(at(image, 200, 38)) < 80)
            tell(locked=True)
            until("the bar stays after locking", lambda image: same(image, line, panel))
        tell(locked=False)
        until("the bar isn't there", lambda image: max(at(image, 200, 38)) < 80)
        for x, y in [(130, 47), (200, 250)]:
            desk.click(x, y)
        assert desk.clicks() == before, "a click went through the unlocked window"
        assert desk.focused(), "it took the keyboard"
        # Dragged by its bar, then pulled larger by a corner. The core is told once each.
        for start, steps, place in [((130, 47), (100, 60), (132, 92, 400, 480)), ((531, 571), (60, 40), (132, 92, 460, 520))]:
            told = len(moves(chat))
            desk.hand("to", *start)
            desk.hand("down")
            for _ in range(10):
                desk.hand("by", steps[0] / 10, steps[1] / 10)
            time.sleep(.1)
            desk.hand("up")
            wait(lambda: len(moves(chat)) > told)
            found = tuple(moves(chat)[-1][k] for k in ("x", "y", "width", "height"))
            assert all(abs(a - b) <= 2 for a, b in zip(found, place)), (found, place)
            assert len(moves(chat)) == told + 1
            options.update(zip(("x", "y", "width", "height"), found))
        x = options["x"] + options["width"]
        desk.click(x - 60, options["y"] + 17)
        wait(lambda: any(e.get("lock") for e in chat.events))
        desk.click(x - 17, options["y"] + 17)
        wait(lambda: any(e.get("hide") for e in chat.events))
        assert desk.focused()
        tell(locked=True, x=32, y=32, width=400, height=480)

        if args.out:
            gallery(args.out, desk, chat, tell, until, base)
        if not desk.wayland:
            # Another window goes on top and the window manager says so: it comes back above.
            chat.send(clear=True, line={"text": "Above", "user": "Sam", "platform": "twitch"})
            until("no line came", lambda image: not same(image, base, last))
            desk.run("xdotool", "windowraise", desk.game)
            root = desk.run("xdotool", "getwindowfocus").decode().strip()
            desk.run("xprop", "-root", "-f", "_NET_ACTIVE_WINDOW", "32x", "-set", "_NET_ACTIVE_WINDOW", root)
            until("it stayed under the game", lambda image: not same(image, base, last))
            assert desk.focused()
        if kind == "composite":
            desk.decompose()
            wait(lambda: chat.events[-1].get("composite") is False)
            desk.compose()
            wait(lambda: chat.events[-1].get("composite") is True)
            until("it was lost with the compositor", lambda image: not same(image, base, last))
        if kind == "wayland":
            # A second screen, taken away with the chat on it, and the one left made smaller.
            desk.sway("create_output")
            wait(lambda: len(chat.events[-1].get("screens", [])) == 2)
            tell(screen="HEADLESS-2", x=2500, y=1800, locked=False)
            time.sleep(.2)
            desk.sway("output", "HEADLESS-2", "unplug")
            wait(lambda: chat.events[-1].get("screens") == ["HEADLESS-1"])
            desk.sway("output", "HEADLESS-1", "resolution", "640x480")
            wait(lambda: desk.look().size == (640, 480))
            until("it isn't on the screen that is left", lambda image: max(at(image, 440, 6)) < 80)
        # The display is gone: it ends, and the core starts it again once there is one.
        desk.kill()
        assert chat.app.wait(5) not in (0, 101), desk.log.read_text()[-2000:]
        print(f"{kind}: see-through, clicks, focus, on top, fade, quiet, flood, emote, lock, drag, screens passed", flush=True)


def moves(chat):
    return [e["move"] for e in chat.events if "move" in e]


def gallery(out, desk, chat, tell, until, base):
    """Every look over a bright, a dark and a busy picture, locked and unlocked."""
    out.mkdir(parents=True, exist_ok=True)
    me = {"me": ["pedro"]}
    chat.send(clear=True)
    for line in LINES(desk.tmp):
        chat.send(line=line)
    tell(height=560)
    for background in ("bright", "dark", "busy"):
        desk.scene.write_text(background)
        n = len(desk.events)
        desk.refresh()
        wait(lambda: len(desk.events) > n)
        for look in ("default", "compact", "bubble"):
            for locked in (True, False):
                tell(look=look, locked=locked)
                chat.send(settings=chat.settings, title="Floating chat", lockLabel="Lock", **me)
                time.sleep(.15)
                bar = (60, 36, 330, 60)

                def right(image):
                    dark = max(image.getpixel((330, 38))) < 60
                    return dark if not locked and background == "bright" else True
                image = until("the look didn't change", right)
                target = out / f"{desk.kind}-{background}-{look}-{'locked' if locked else 'unlocked'}.png"
                image.crop((0, 0, 480, 620)).save(target)
                print(target.resolve(), flush=True)
    desk.scene.write_text("bright")
    n = len(desk.events)
    desk.refresh()
    wait(lambda: len(desk.events) > n)
    tell(look="default", locked=True, height=480)


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--bin", type=Path, default=Path("target/fast/Streamerz"))
    parser.add_argument("--out", type=Path)
    parser.add_argument("--only", choices=KINDS)
    args = parser.parse_args()
    if args.only:
        return check(args.only, args)
    # Each display is a world of its own: all at once takes as long as the slowest.
    again = [sys.executable, "-P", __file__, "--bin", args.bin] + (["--out", args.out] if args.out else [])
    runs = [sp.Popen([str(c) for c in [*again, "--only", kind]]) for kind in KINDS]
    sys.exit(max(p.wait() for p in runs))


if __name__ == "__main__":
    main()

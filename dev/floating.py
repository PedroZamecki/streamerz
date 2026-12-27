#!/usr/bin/env python3
"""Measure the two chat windows on a private display, in about a minute. Build with --features dev-ui.

    cargo build --profile fast --features dev-ui && python3 -P dev/floating.py
"""
import argparse
from contextlib import contextmanager
from io import BytesIO
import json
import os
import random
from pathlib import Path
import statistics
import subprocess as sp
import sys
import tempfile
import threading
import time

# Last, not first: dev/locale.py has the name of a module of Python's own.
sys.path.append(str(Path(__file__).resolve().parent))


def wait(check, timeout=8):
    end = time.monotonic() + timeout
    while time.monotonic() < end:
        result = check()
        if result:
            return result
        time.sleep(.02)
    raise TimeoutError(f"{timeout} s over, line {check.__code__.co_firstlineno}")


def stop(p):
    if p.poll() is None:
        p.terminate()
        try:
            p.wait(4)
        except sp.TimeoutExpired:
            p.kill()
            p.wait(4)


def own_x(env, size):
    """An X display of its own. The low numbers belong to desktops, and another test may pick one at the same moment."""
    for _ in range(40):
        number = random.randrange(320, 900)
        lock = Path(f"/tmp/.X{number}-lock")
        if lock.exists() or Path(f"/tmp/.X11-unix/X{number}").exists():
            continue
        server = sp.Popen(["Xvfb", f":{number}", "-screen", "0", f"{size}x24", "-noreset", "-nolisten", "tcp"], env=env,
                          stdout=sp.DEVNULL, stderr=sp.DEVNULL)
        wait(lambda: server.poll() is not None or Path(f"/tmp/.X11-unix/X{number}").exists())
        if server.poll() is None and lock.exists() and lock.read_text().strip() == str(server.pid):
            return number, server
        stop(server)
    raise RuntimeError("no free X display")


@contextmanager
def display(kind, renderer="pixman", size="960x640"):
    with tempfile.TemporaryDirectory(prefix="streamerz-float-") as tmp:
        root = Path(tmp)
        env = {k: v for k, v in os.environ.items() if k not in (
            "WAYLAND_DISPLAY", "DISPLAY", "SWAYSOCK", "HYPRLAND_INSTANCE_SIGNATURE",
            "STREAMERZ_CONFIG", "DBUS_SESSION_BUS_ADDRESS", "XAUTHORITY", "WAYLAND_SOCKET")}
        env["XDG_SESSION_TYPE"] = "wayland" if kind == "wayland" else "x11"
        env.update(HOME=tmp, XDG_RUNTIME_DIR=tmp, XDG_CONFIG_HOME=tmp, XDG_CACHE_HOME=tmp,
                   XDG_DATA_HOME=tmp, XDG_STATE_HOME=tmp, DBUS_SESSION_BUS_ADDRESS="unix:path=" + tmp + "/none")
        if kind == "wayland":
            config = root / "sway.conf"
            config.write_text(f"output HEADLESS-1 resolution {size}\nxwayland disable\ndefault_border none\n")
            compositor = sp.Popen(["sway", *(["-d"] if env.get("STREAMERZ_SWAY_DEBUG") else []), "-c", config], stdout=sp.DEVNULL,
                                  env=dict(env, WLR_BACKENDS="headless", WLR_RENDERER=renderer, WLR_LIBINPUT_NO_DEVICES="1"))
        else:
            number, compositor = own_x(env, size)
        try:
            if kind == "wayland":
                env["WAYLAND_DISPLAY"] = wait(lambda: next(root.glob("wayland-*[0-9]"), None)).name
                env["SWAYSOCK"] = str(wait(lambda: next(root.glob("sway-ipc*.sock"), None)))
            else:
                env["DISPLAY"] = f":{number}"
            env["STREAMERZ_DISPLAY_PID"] = str(compositor.pid)
            yield env
        finally:
            stop(compositor)


# A desktop's bus of its own, with no service to start: nothing of the real desktop answers there.
BUS = """<!DOCTYPE busconfig PUBLIC "-//freedesktop//DTD D-Bus Bus Configuration 1.0//EN"
 "http://www.freedesktop.org/standards/dbus/1.0/busconfig.dtd">
<busconfig><type>session</type><listen>unix:path={path}</listen><auth>EXTERNAL</auth>
<policy context="default"><allow send_destination="*" eavesdrop="true"/><allow eavesdrop="true"/><allow own="*"/></policy>
</busconfig>"""


def private_bus(stack, env):
    home = Path(env["HOME"])
    path, config = home / "bus", home / "bus.conf"
    config.write_text(BUS.format(path=path))
    daemon = sp.Popen(["dbus-daemon", f"--config-file={config}", "--nofork"], env=env)
    stack.callback(stop, daemon)
    wait(path.exists)
    env["DBUS_SESSION_BUS_ADDRESS"] = f"unix:path={path}"


def private_desktop(stack, kind, size):
    if kind == "hyprland":
        import importlib.util
        spec = importlib.util.spec_from_file_location("motion", Path(__file__).parent / "floating-motion.py")
        motion = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(motion)
        env, _, ctl = motion.hyprland(stack)
        return env, (1536, 864), 1.25, ctl
    scale = 1.5 if kind == "scaled" else 1
    backend = "wayland" if kind in ("sway", "scaled") else "x11"
    env = stack.enter_context(display(backend, "gles2", "%dx%d" % size))
    if scale != 1:
        sp.run(["swaymsg", "-q", "output", "HEADLESS-1", "resolution",
                f"{int(size[0]*scale)}x{int(size[1]*scale)}", "scale", str(scale)], env=env, check=True, timeout=8)
    return env, size, scale, None


class Pointer:
    """Real input and screenshots, only inside a display created by display()."""

    def __init__(self, kind, env, stack, size, scale=1):
        self.kind, self.env, self.stack = kind, env, stack
        self.wayland = "WAYLAND_DISPLAY" in env
        self.tmp = Path(env["HOME"])
        self.size, self.scale = size, scale
        if self.wayland:
            cargo = Path(os.environ.get("CARGO_HOME", Path.home() / ".cargo"))
            xml = next(cargo.glob("registry/src/*/wayland-protocols-wlr-*/wlr-protocols/unstable/wlr-virtual-pointer-unstable-v1.xml"))
            self.run("wayland-scanner", "client-header", xml, self.tmp / "pointer.h")
            self.run("wayland-scanner", "private-code", xml, self.tmp / "pointer.c")
            self.run("cc", Path(__file__).parent / "floating-pointer.c", self.tmp / "pointer.c", "-I", self.tmp, "-o", self.tmp / "pointer", "-lwayland-client", "-lm")
            self.env["STREAMERZ_PRIVATE_SWAY"] = "1"
            self.mouse, self.mouse_say, _ = self.start(self.tmp / "pointer", *map(str, size))
            wait(lambda: self.mouse)

    def composite(self):
        self.run("cc", Path(__file__).parent / "floating-compositor.c", "-o", self.tmp / "compositor",
                 "-lX11", "-lXcomposite", "-lXfixes", "-lXrender")
        self.env["STREAMERZ_PRIVATE_XVFB"] = "1"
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

    def look(self):
        """What the screen shows, in points."""
        from PIL import Image, ImageGrab
        if self.kind == "composite":
            n = len(self.paints)
            self.paint()
            wait(lambda: len(self.paints) > n)
        if self.wayland:
            image = Image.open(BytesIO(self.run("grim", "-t", "ppm", "-"))).convert("RGB")
        else:
            image = ImageGrab.grab(xdisplay=self.env["DISPLAY"]).convert("RGB")
        return image if self.scale == 1 or image.size == self.size else image.resize(self.size, Image.Resampling.BOX)

    def hand(self, *what):
        if self.wayland:
            n = len(self.mouse)
            self.mouse_say(" ".join(map(str, what)))
            return wait(lambda: len(self.mouse) > n)
        name, *at = what
        self.run("xdotool", *{"to": ["mousemove"], "by": ["mousemove_relative", "--"],
                              "down": ["mousedown", "1"], "up": ["mouseup", "1"], "wheel": ["click", "5"]}[name], *map(str, at if name in ("to", "by") else ()))


class Surface:
    def __init__(self, binary, env, proof=False, log=None):
        self.frames = []
        # What each frame said of itself, and the settings sent last.
        self.said = []
        self.events = []
        self.settings = {}
        self.app = sp.Popen([binary, "--floating-proof" if proof else "--floating-chat"],
                            stdin=sp.PIPE, stdout=sp.PIPE, stderr=log, text=True, env=env)

        def collect():
            for line in self.app.stdout:
                event = json.loads(line)
                if "frame" in event:
                    self.said.append(event)
                    self.frames.append(time.monotonic())
                else:
                    self.events.append(event)
        threading.Thread(target=collect, daemon=True).start()

    def send(self, **fields):
        self.settings = fields.get("settings", self.settings)
        self.app.stdin.write(json.dumps(fields) + "\n")
        self.app.stdin.flush()

    def close(self):
        try:
            self.app.stdin.close()
        except BrokenPipeError:
            pass
        stop(self.app)


def usage(pid):
    root = Path(f"/proc/{pid}")
    usage = dict(line.split(":", 1) for line in (root / "status").read_text().splitlines())
    cpu = sum(map(int, (root / "stat").read_text().rsplit(")", 1)[1].split()[11:13])) / os.sysconf("SC_CLK_TCK")
    clients = {}
    # Sway may set its own priority, so the system keeps this of it to itself.
    for fd in (root / "fdinfo").iterdir() if os.access(root / "fdinfo", os.R_OK) else ():
        try:
            info = dict(line.split(":", 1) for line in fd.read_text().splitlines() if ":" in line)
        except FileNotFoundError:
            continue
        if "drm-engine-render" in info:
            clients[info["drm-client-id"]] = (int(info["drm-engine-render"].split()[0]) / 1e6,
                                              int(info.get("drm-resident-system0", "0").split()[0]) / 1024)
    rss, own = [int(usage[key].split()[0]) / 1024 for key in ("VmRSS", "RssAnon")]
    return rss, own, cpu, *(sum(client[n] for client in clients.values()) for n in (0, 1))


def benchmark(args):
    from floating_lines import emote
    print("| Window | Messages a second | Memory (MiB) | Own (MiB) | Graphics (MiB) | CPU (%) | Compositor CPU (%) | GPU (ms a second) | Frames a second | To the screen (ms) |")
    print("| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |")
    with display("wayland", args.renderer) as env:
        compositor = int(env["STREAMERZ_DISPLAY_PID"])
        for proof in (True, False):
            app = Surface(args.bin, env, proof)
            try:
                app.send(settings={"locked": True, "seconds": 300})
                for n in range(15):
                    app.send(line=said(n))

                def ready():
                    assert app.app.poll() is None, "renderer quit"
                    return app.frames
                wait(ready, 25)
                time.sleep(2)
                for rate in (0, 2, 20):
                    row(args, app, compositor, "GPUI" if proof else "native", rate)
                if not proof:
                    # The comparison window only knows words.
                    for _ in range(3):
                        app.send(line=emote(env["HOME"]))
                    time.sleep(.5)
                    row(args, app, compositor, "native, 3 moving emotes", 0, True)
            finally:
                app.close()


def said(n):
    return {"text": f"Sam  Welcome to the stream {n}"}


def row(args, app, compositor, name, rate, moving=False):
    """Measures `rate` lines a second for a while."""
    before, others = usage(app.app.pid), usage(compositor)
    count, start, times = len(app.frames), time.monotonic(), []
    for n in range(rate * args.seconds):
        times.append(time.monotonic())
        app.send(line=said(n))
        time.sleep(max(0, start + (n + 1) / rate - time.monotonic()))
    if not rate:
        time.sleep(args.seconds)
    took = time.monotonic() - start
    after, theirs = usage(app.app.pid), usage(compositor)
    frames = app.frames[count:]
    waits = [next((1000 * (f - t) for f in frames if f > t), None) for t in times]
    waits = [ms for ms in waits if ms is not None]
    ms = f"{statistics.median(waits):.1f}" if waits else "-"
    share = lambda a, b, n: (b[n] - a[n]) / took
    print(f"| {name} | {rate} | {after[0]:.1f} | {after[1]:.1f} | {after[4]:.1f} | {100 * share(before, after, 2):.2f} | "
          f"{100 * share(others, theirs, 2):.2f} | {share(before, after, 3):.1f} | "
          f"{len(frames) / took:.1f} | {ms} |", flush=True)
    assert app.app.poll() is None
    assert rate or moving or not frames, "drew with nothing new"


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--bin", type=Path, default=Path("target/fast/Streamerz"))
    parser.add_argument("--seconds", type=int, default=6, help="for each row")
    parser.add_argument("--renderer", choices=["vulkan", "gles2", "pixman"], default="vulkan")
    benchmark(parser.parse_args())

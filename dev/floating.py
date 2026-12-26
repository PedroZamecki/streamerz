#!/usr/bin/env python3
"""Measure the two chat surfaces on a private display. Build with --features dev-ui."""
import argparse
from contextlib import contextmanager
import json
import os
from pathlib import Path
import statistics
import subprocess as sp
import tempfile
import threading
import time


def wait(check, timeout=8):
    end = time.monotonic() + timeout
    while time.monotonic() < end:
        result = check()
        if result:
            return result
        time.sleep(.02)
    raise TimeoutError(check)


def stop(p):
    if p.poll() is None:
        p.terminate()
        try:
            p.wait(4)
        except sp.TimeoutExpired:
            p.kill()
            p.wait(4)


@contextmanager
def display(kind, renderer="pixman"):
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
            config.write_text("output HEADLESS-1 resolution 960x640\nxwayland disable\ndefault_border none\n")
            compositor = sp.Popen(["sway", *(["-d"] if env.get("STREAMERZ_SWAY_DEBUG") else []), "-c", config], stdout=sp.DEVNULL,
                                  env=dict(env, WLR_BACKENDS="headless", WLR_RENDERER=renderer, WLR_LIBINPUT_NO_DEVICES="1"))
        else:
            number = next(n for n in range(320, 900) if not Path(f"/tmp/.X11-unix/X{n}").exists() and not Path(f"/tmp/.X{n}-lock").exists())
            compositor = sp.Popen(["Xvfb", f":{number}", "-screen", "0", "960x640x24", "-nolisten", "tcp"],
                                  stdout=sp.PIPE, env=env, text=True)
        try:
            if kind == "wayland":
                env["WAYLAND_DISPLAY"] = wait(lambda: next(root.glob("wayland-*[0-9]"), None)).name
                env["SWAYSOCK"] = str(wait(lambda: next(root.glob("sway-ipc*.sock"), None)))
            else:
                wait(lambda: Path(f"/tmp/.X11-unix/X{number}").exists())
                assert compositor.poll() is None
                env["DISPLAY"] = f":{number}"
            env["STREAMERZ_DISPLAY_PID"] = str(compositor.pid)
            yield env
        finally:
            stop(compositor)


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
    for fd in (root / "fdinfo").iterdir():
        try:
            info = dict(line.split(":", 1) for line in fd.read_text().splitlines() if ":" in line)
        except FileNotFoundError:
            continue
        if "drm-engine-render" in info:
            clients[info["drm-client-id"]] = int(info["drm-engine-render"].split()[0])
    rss, own = [int(usage[key].split()[0]) / 1024 for key in ("VmRSS", "RssAnon")]
    return rss, own, cpu, sum(clients.values()) / 1e6


def benchmark(args):
    print("Renderer | messages/s | RSS MiB | anonymous MiB | CPU % | GPU ms | frames | median ms to draw")
    with display("wayland", args.renderer) as env:
        for proof in (True, False):
            app = Surface(args.bin, env, proof)
            try:
                app.send(settings={"locked": True, "seconds": 300})
                for n in range(15):
                    app.send(line={"text": f"Sam  Welcome to the stream {n}"})
                def ready():
                    assert app.app.poll() is None, "renderer quit"
                    return app.frames
                wait(ready, 25)
                time.sleep(2)
                for rate in (0, 2, 20):
                    _, _, cpu, gpu = usage(app.app.pid)
                    count = len(app.frames)
                    start = time.monotonic()
                    times = []
                    for n in range(rate * args.seconds):
                        times.append(time.monotonic())
                        app.send(line={"text": f"Sam  Welcome to the stream {n}"})
                        time.sleep(max(0, start + (n + 1) / rate - time.monotonic()))
                    if not rate:
                        time.sleep(args.seconds)
                    rss, own, after, render = usage(app.app.pid)
                    frames = app.frames[count:]
                    latency = [1000 * (f - t) for f, t in zip(frames, times)]
                    ms = f"{statistics.median(latency):.2f}" if latency and len(times) == len(frames) else "-"
                    print(f"{'GPUI' if proof else 'native'} | {rate} | {rss:.1f} | {own:.1f} | "
                          f"{100 * (after - cpu) / args.seconds:.2f} | {render - gpu:.2f} | {len(frames)} | {ms}", flush=True)
                    assert app.app.poll() is None
                    assert rate or not frames
            finally:
                app.close()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bin", type=Path, default=Path("target/fast/Streamerz"))
    parser.add_argument("--seconds", type=int, default=8)
    parser.add_argument("--renderer", choices=["vulkan", "gles2", "pixman"], default="vulkan")
    benchmark(parser.parse_args())

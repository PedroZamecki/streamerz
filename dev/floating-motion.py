#!/usr/bin/env python3
"""Measure drag and resize against a native window on Hyprland nested in private headless Sway."""
import argparse
import bisect
from concurrent.futures import ProcessPoolExecutor
from contextlib import ExitStack
import json
import math
import os
from pathlib import Path
import statistics
import subprocess as sp
import sys
import tempfile
import time

HERE = Path(__file__).resolve().parent
sys.path.append(str(HERE))
from floating import Surface, display, said, stop, wait


def measure(label, data):
    rows = [line.split() for line in data.splitlines()]
    points = [tuple(map(float, row[1:])) for row in rows if row[0] == "P"]
    frames = [tuple(map(float, row[1:4])) for row in rows if row[0] == "F"]
    release = next(float(row[1]) for row in rows if row[0] == "U")
    assert len(frames) >= 75 and frames[0][0] < points[0][0] and frames[-1][0] > release + 200
    times = [p[0] for p in points]
    origin = frames[0][1:]
    errors, still, tail = [], 0, []
    previous = pointer = (0, 0)
    for t, x, y in frames:
        if t < times[0]:
            continue
        moved = (x - origin[0], y - origin[1])
        at = points[bisect.bisect_right(times, t) - 1][1:]
        distance = math.dist(moved, at)
        if t < release:
            errors.append(distance)
            still += previous == moved and pointer != at
        else:
            tail.append(distance)
        previous, pointer = moved, at
    median = statistics.median(errors)
    print(f"{label}: {len(errors)} frames, median {median:.1f}, worst {max(errors):.1f} points, "
          f"{still} stalled, after release peak {max(tail):.1f}, settled {tail[-1]:.1f}", flush=True)
    return median, sorted(errors)[int(.95 * len(errors))], still / len(errors), tail[-1]


def build(root):
    cargo = Path(os.environ.get("CARGO_HOME", Path.home() / ".cargo"))
    files = []
    for name in ("wlr-screencopy", "wlr-virtual-pointer"):
        xml = next(cargo.glob(f"registry/src/*/wayland-protocols-wlr-*/wlr-protocols/unstable/{name}-unstable-v1.xml"))
        for mode, suffix in [("client-header", ".h"), ("private-code", ".c")]:
            sp.run(["wayland-scanner", mode, xml, root / (name + suffix)], check=True)
        files.append(root / (name + ".c"))
    sp.run(["gcc", "-O2", HERE / "floating-motion.c", *files, "-I", root, "-lwayland-client", "-lm",
            "-o", root / "motion"], check=True)
    sp.run(["gcc", "-shared", "-fPIC", HERE / "floating-nested.c", "-ldl", "-o", root / "nested.so"], check=True)


def hyprland(stack):
    """A Hyprland of 1920x1080 at 125% inside a hidden Sway. Returns its environment, folder and `hyprctl`."""
    env = stack.enter_context(display("wayland", "gles2"))
    sp.run(["swaymsg", "-q", "output", "HEADLESS-1", "resolution", "1920x1080"], env=env, timeout=5, check=True)
    root = Path(stack.enter_context(tempfile.TemporaryDirectory(prefix="float-")))
    build(root)
    parent = str(Path(env["XDG_RUNTIME_DIR"]) / env["WAYLAND_DISPLAY"])
    env.pop("SWAYSOCK")
    env.update(WAYLAND_DISPLAY=parent, XDG_RUNTIME_DIR=str(root), LIBSEAT_BACKEND="none", HYPRLAND_NO_SD_VARS="1",
               HYPRLAND_NO_SD_NOTIFY="1", HYPRLAND_NO_CRASHREPORTER="1", GSETTINGS_BACKEND="memory")
    child = sp.Popen(["Hyprland", "-c", HERE / "floating-motion.lua"], cwd=root,
                     env=dict(env, LD_PRELOAD=str(root / "nested.so")), stdout=sp.DEVNULL)
    stack.callback(stop, child)
    sock = wait(lambda: next(root.glob("wayland-*[0-9]"), None), 15)
    env.update(WAYLAND_DISPLAY=sock.name, HYPRLAND_INSTANCE_SIGNATURE=next((root / "hypr").iterdir()).name,
               STREAMERZ_PRIVATE_SWAY="1")

    def ctl(*cmd):
        return json.loads(sp.check_output(["hyprctl", "-j", *cmd], env=env, timeout=4))

    time.sleep(.6)
    m = wait(lambda: ctl("monitors"))[0]
    assert (m["width"], m["height"], m["scale"]) == (1920, 1080, 1.25)
    return env, root, ctl


def run(args, resize):
    """One compositor for each, so moving and resizing are measured at the same time."""
    with ExitStack() as stack:
        env, root, ctl = hyprland(stack)
        for native in (True, False):
            with ExitStack() as trial:
                if native:
                    terminal = sp.Popen(["foot", "-o", "colors-dark.background=ffffff", "-W", "360x420",
                                         "sleep", "20"], env=env)
                    trial.callback(stop, terminal)
                    wait(lambda: ctl("clients"))
                    time.sleep(.6)
                    for order in ("resize({ x = 360, y = 420", "move({ x = 60, y = 60"):
                        sp.run(["hyprctl", "dispatch", f"hl.dsp.window.{order}, relative = false }})"],
                               env=env, check=True, timeout=5, stdout=sp.DEVNULL)
                    time.sleep(.6)
                    c = ctl("clients")[0]
                    x, y = c["at"]
                    w, h = c["size"]
                else:
                    app = Surface(args.bin, env)
                    trial.callback(app.close)
                    x, y, w, h = 60, 60, 360, 420
                    app.send(settings=dict(locked=False, seconds=300, x=x, y=y, width=w, height=h),
                             title="Floating chat", lockLabel="Lock")
                    for i in range(6):
                        app.send(line=said(i))
                    wait(lambda: app.events)
                    time.sleep(.8)
                dx, dy = (w - 3, h - 3) if resize else (60, 18)
                button = (274 if resize else 273) if native else 272
                cmd = [root / "motion", "1536", "864", str(x + dx), str(y + dy), str(button),
                       "800", "1.25", str(int(resize))]
                data = sp.check_output(cmd, env=env, text=True, timeout=10)
                label = ("native" if native else "chat") + ("-resize" if resize else "-move")
                if args.out:
                    args.out.mkdir(parents=True, exist_ok=True)
                    (args.out / (label + ".txt")).write_text(data)
                median, p95, stalls, end = measure(label, data)
                assert end < 18 and stalls < .2, label
                if native:
                    target = median, p95
                else:
                    assert median <= target[0] + 14 and p95 <= target[1] + 15, label
                    assert any("move" in e for e in app.events)
            time.sleep(.5)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bin", type=Path, default=Path("target/fast/Streamerz"))
    parser.add_argument("--out", type=Path)
    args = parser.parse_args()
    with ProcessPoolExecutor(2) as pool:
        for done in [pool.submit(run, args, resize) for resize in (False, True)]:
            done.result()

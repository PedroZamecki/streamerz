#!/usr/bin/env python3
"""Check that the window follows the desktop's look, live, on X11 and on Wayland.

It covers an Omarchy palette and a switch to a light Omarchy theme, the portal's accent, high
contrast and reduced motion, Desktop colours off, and a forced theme. Every colour the window paints
with is read back from the renderer (`ui theme`) and checked for WCAG contrast, and each step is saved
as a screenshot. Last, the idle window must sleep: its renderer may wake at most IDLE_WAKEUPS times a
second and use at most IDLE_CPU percent of a core (an X11 window used to draw 60 frames a second).

Everything runs on a display, a D-Bus (with dev/fake-portal.py) and folders of its own, so the real
desktop, its theme and its settings are never touched.

Build: cargo build --profile fast --features dev-ui
Run:   python3 -P dev/theme-check.py [--display x11|wayland|both] [--out target/theme-check]
Needs: Xvfb (X11), sway (Wayland, run headless), dbus-daemon and PyGObject (python3-gi).
"""
import sys
from pathlib import Path
# Last on the path: dev/locale.py must not stand in for the standard library's locale.
sys.path.append(str(Path(__file__).resolve().parent))
import harness as smoke

import argparse
import json
import os
import shutil
import socket
import subprocess
import tempfile
import time
import uuid

MOCHA = """# Catppuccin Mocha, as Omarchy ships it
mode = "dark"
accent = "#89b4fa"
background = "#1e1e2e"
dark_background = "#161622"
darker_background = "#101019"
lighter_background = "#313244"
foreground = "#cdd6f4"
red = "#f38ba8"
green = "#a6e3a1"
yellow = "#f9e2af"
blue = "#89b4fa"
"""
LATTE = """# Catppuccin Latte (light)
mode = "light"
accent = "#1e66f5"
background = "#eff1f5"
foreground = "#4c4f69"
red = "#d20f39"
green = "#40a02b"
"""
# The idle window's budget (measured: 0 wakeups a second, 0.0% CPU, on X11 and Wayland).
IDLE_WAKEUPS = 2.0
IDLE_CPU = 0.5
# GNOME's blue accent, as the portal gives it.
PORTAL_ACCENT = [0x35 / 255, 0x84 / 255, 0xe4 / 255]


def luminance(hex_colour):
    def channel(c):
        c /= 255
        return c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4
    r, g, b = (int(hex_colour[i:i + 2], 16) for i in (1, 3, 5))
    return 0.2126 * channel(r) + 0.7152 * channel(g) + 0.0722 * channel(b)


def contrast(a, b):
    a, b = luminance(a), luminance(b)
    return (max(a, b) + 0.05) / (min(a, b) + 0.05)


def children(pid):
    found = []
    for task in Path(f"/proc/{pid}/task").iterdir():
        try:
            found += [int(child) for child in (task / "children").read_text().split()]
        except OSError:
            pass
    return found


def counters(pid):
    """CPU ticks and context switches (all threads) of a process."""
    fields = Path(f"/proc/{pid}/stat").read_text().rsplit(")", 1)[1].split()
    switches = 0
    for task in Path(f"/proc/{pid}/task").iterdir():
        try:
            for line in (task / "status").read_text().splitlines():
                if line.startswith(("voluntary_ctxt_switches", "nonvoluntary_ctxt_switches")):
                    switches += int(line.split()[1])
        except OSError:  # a thread ended
            pass
    return int(fields[11]) + int(fields[12]), switches


def idle(pid, seconds=5.0):
    """Wakeups a second and CPU percent of a process over a few quiet seconds."""
    ticks, switches = counters(pid)
    start = time.monotonic()
    time.sleep(seconds)
    ticks2, switches2 = counters(pid)
    span = time.monotonic() - start
    return (switches2 - switches) / span, 100 * (ticks2 - ticks) / os.sysconf("SC_CLK_TCK") / span


def free_port():
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


def wait(what, check, seconds=15):
    deadline = time.monotonic() + seconds
    last = None
    while time.monotonic() < deadline:
        try:
            last = check()
            if last:
                return last
        except Exception as error:  # the window may still be starting
            last = error
        time.sleep(0.1)
    raise RuntimeError(f"timed out waiting for {what} (last: {last})")


def start_display(kind, root, procs):
    """A private display: Xvfb for X11, headless sway (software) for Wayland. Returns its environment."""
    if kind == "x11":
        number = next(n for n in range(120, 200) if not Path(f"/tmp/.X11-unix/X{n}").exists() and not Path(f"/tmp/.X{n}-lock").exists())
        procs.append(subprocess.Popen(["Xvfb", f":{number}", "-screen", "0", "1600x1000x24", "-nolisten", "tcp"],
                                      stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL))
        wait("Xvfb", lambda: Path(f"/tmp/.X11-unix/X{number}").exists())
        return {"DISPLAY": f":{number}"}
    runtime = root / "run"
    runtime.mkdir(mode=0o700)
    config = root / "sway.conf"
    config.write_text("output HEADLESS-1 resolution 1600x1000\nxwayland disable\n")
    env = {k: v for k, v in os.environ.items() if k not in ("DISPLAY", "WAYLAND_DISPLAY", "SWAYSOCK", "HYPRLAND_INSTANCE_SIGNATURE")}
    env.update(XDG_RUNTIME_DIR=str(runtime), WLR_BACKENDS="headless", WLR_RENDERER="pixman", WLR_LIBINPUT_NO_DEVICES="1")
    procs.append(subprocess.Popen(["sway", "-c", str(config)], env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL))
    socket_path = wait("sway", lambda: next(iter(sorted(runtime.glob("wayland-*[0-9]"))), None))
    return {"XDG_RUNTIME_DIR": str(runtime), "WAYLAND_DISPLAY": socket_path.name}


def start_bus(procs):
    bus = subprocess.Popen(["dbus-daemon", "--session", "--nofork", "--print-address=1"], stdout=subprocess.PIPE, text=True)
    procs.append(bus)
    return bus.stdout.readline().strip()


def check(kind, args, out):
    out.mkdir(parents=True, exist_ok=True)
    procs = []
    with tempfile.TemporaryDirectory(prefix="streamerz-theme-") as root:
        root = Path(root)
        try:
            # Omarchy's layout: the current theme's colours under the state folder.
            current = root / "state" / "omarchy" / "current"
            (current / "theme").mkdir(parents=True)
            (current / "theme" / "colors.toml").write_text(MOCHA)
            (current / "theme.name").write_text("catppuccin\n")
            port = free_port()
            smoke.PORT = port
            name = "Streamerz theme test " + uuid.uuid4().hex
            config = root / "config" / "streamerz"
            config.mkdir(parents=True)
            (config / "fixture.json").write_text(json.dumps({
                "start_hidden": False, "locale": "en_US", "theme": "system", "updates": "ignore",
                "instance_name": name, "websockets": {"port": port},
            }))
            address = start_bus(procs)
            portal = subprocess.Popen(
                [sys.executable, "-P", str(Path(__file__).resolve().parent / "fake-portal.py"),
                 "org.freedesktop.appearance color-scheme 1",
                 f"org.freedesktop.appearance accent-color {json.dumps(PORTAL_ACCENT)}",
                 "org.freedesktop.appearance contrast 0",
                 "org.freedesktop.appearance reduced-motion 0"],
                env=dict(os.environ, DBUS_SESSION_BUS_ADDRESS=address), stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)
            procs.append(portal)
            if portal.stdout.readline().strip() != "ready":
                raise RuntimeError("the fake portal did not start")

            def portal_set(namespace, key, value):
                portal.stdin.write(f"{namespace} {key} {json.dumps(value)}\n")
                portal.stdin.flush()
                if not portal.stdout.readline().startswith("changed"):
                    raise RuntimeError("the fake portal did not change the setting")

            env = {k: v for k, v in os.environ.items() if k not in ("DISPLAY", "WAYLAND_DISPLAY", "HYPRLAND_INSTANCE_SIGNATURE", "XDG_CURRENT_DESKTOP")}
            env.update(start_display(kind, root, procs))
            env.update(XDG_CONFIG_HOME=str(root / "config"), XDG_STATE_HOME=str(root / "state"),
                       DBUS_SESSION_BUS_ADDRESS=address, STREAMERZ_DEV="1", STREAMERZ_DEV_PORT=str(port))
            binary = root / "Streamerz"
            try:
                os.link(args.binary.resolve(), binary)
            except OSError:
                shutil.copy2(args.binary.resolve(), binary)
            log = (out / "runtime.log").open("w")
            app = subprocess.Popen([str(binary), "--config", str(config / "fixture.json")], env=env, stdout=log, stderr=log)
            procs.append(app)
            ws = wait("the backend", lambda: smoke.Ws(expected_name=name), 30)

            def ui(command):
                reply = ws.ask({"request": "StreamerzUi", "id": "theme-test", "do": command})
                if reply.get("status") != "ok":
                    raise RuntimeError(reply)
                return reply.get("result", "")

            def theme():
                return json.loads(ui("theme"))

            def setting(key, value):
                reply = ws.ask({"request": "StreamerzCoreSetting", "id": "theme-test", "domain": "settings", "key": key, "value": value})
                if reply.get("status") not in (None, "ok") and "error" in reply:
                    raise RuntimeError(reply)

            def until(what, test):
                return wait(what, lambda: (lambda t: t if test(t) else None)(theme()))

            def shot(stem):
                path = out / (stem + ".png")
                if kind == "wayland":
                    # Wayland has no capture of one window: the headless output holds only this one.
                    if shutil.which("grim"):
                        time.sleep(0.3)
                        subprocess.run(["grim", str(path)], env=env, check=True)
                    return
                result = ui(f"shot {path}")
                if not result.startswith("saved "):
                    raise RuntimeError(result)

            def readable(t, ratio=4.5):
                for key in ("foreground", "quiet", "link"):
                    assert contrast(t[key], t["background"]) >= ratio, (key, t)
                for key in ("up", "down"):
                    assert contrast(t[key], t["background"]) >= 3, (key, t)
                assert contrast(t["primaryForeground"], t["primary"]) >= 3, t

            wait("the window", lambda: ui("pageready") == "true", 30)
            # Settings shows the accent (switches) and quiet text (descriptions).
            result = ui("page Settings")
            assert result == "ok", result
            wait("the Settings page", lambda: ui("pageready") == "true", 30)
            # The Omarchy palette, with its own accent over the portal's.
            t = until("the Omarchy palette", lambda t: t["background"] == "#1e1e2e")
            assert t["dark"] and t["sidebar"] == "#161622" and t["primary"] == "#89b4fa" and t["down"] == "#f38ba8", t
            readable(t)
            shot("1-omarchy-mocha")

            # Omarchy switches to a light theme: the files change, the window follows.
            shutil.rmtree(current / "theme")
            (current / "theme").mkdir()
            (current / "theme" / "colors.toml").write_text(LATTE)
            (current / "theme.name").write_text("catppuccin-latte\n")
            t = until("the light Omarchy theme", lambda t: t["background"] == "#eff1f5")
            assert not t["dark"] and t["primary"] == "#1e66f5" and t["down"] == "#d20f39", t
            wait("Settings to say the system is light", lambda: "System (Light)" in ui("pagedata"))
            readable(t)
            shot("2-omarchy-latte")

            # The desktop asks for high contrast, then for less motion.
            portal_set("org.freedesktop.appearance", "contrast", 1)
            t = until("high contrast", lambda t: contrast(t["quiet"], t["background"]) >= 7)
            readable(t, 7)
            shot("3-high-contrast")
            portal_set("org.freedesktop.appearance", "reduced-motion", 1)
            until("reduced motion", lambda t: t["reduceMotion"])
            portal_set("org.freedesktop.appearance", "contrast", 0)
            portal_set("org.freedesktop.appearance", "reduced-motion", 0)
            until("normal motion", lambda t: not t["reduceMotion"] and contrast(t["quiet"], t["background"]) < 7)

            # Desktop colours off: Streamerz's own zinc colours (light, as the desktop is).
            setting("desktop_colors", False)
            t = until("the zinc colours", lambda t: t["background"] == "#f4f4f5")
            assert t["primary"] == "#2563eb", t
            readable(t)
            shot("4-desktop-colours-off")

            # Forced dark over the light palette: zinc dark, with the desktop's (portal) accent.
            setting("desktop_colors", True)
            setting("theme", 1)
            t = until("forced dark", lambda t: t["background"] == "#18181b")
            assert t["dark"] and t["primary"] == "#3584e4", t
            readable(t)
            shot("5-forced-dark-portal-accent")

            # The idle window sleeps: nothing changes, so nothing draws.
            renderer = children(app.pid)
            assert len(renderer) == 1, f"expected one renderer, found {renderer}"
            time.sleep(2)
            wakeups, cpu = idle(renderer[0])
            print(f"{kind}: idle renderer {wakeups:.1f} wakeups/s, {cpu:.2f}% CPU", flush=True)
            assert wakeups <= IDLE_WAKEUPS and cpu <= IDLE_CPU, (kind, wakeups, cpu)

            assert app.poll() is None, "the backend stopped"
            text = (out / "runtime.log").read_text(errors="replace")
            assert "panicked" not in text, text[-2000:]
            print(f"ok: {kind}: Omarchy palette and live switch, portal accent, high contrast, reduced motion, "
                  f"desktop colours off, forced dark; every text readable; idle window asleep ({out})", flush=True)
        finally:
            for proc in reversed(procs):
                if proc.poll() is None:
                    proc.terminate()
                    try:
                        proc.wait(5)
                    except subprocess.TimeoutExpired:
                        proc.kill()


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--binary", type=Path, default=Path("target/fast/Streamerz"))
    parser.add_argument("--display", choices=["x11", "wayland", "both"], default="both")
    parser.add_argument("--out", type=Path, default=Path("target/theme-check"))
    args = parser.parse_args()
    kinds = ["x11", "wayland"] if args.display == "both" else [args.display]
    for kind in kinds:
        if kind == "wayland" and not shutil.which("sway"):
            print("skipped: wayland (sway is not installed)")
            continue
        check(kind, args, args.out / kind)


if __name__ == "__main__":
    main()

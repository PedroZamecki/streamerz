#!/usr/bin/env python3
"""Hidden memory and idle CPU of release builds, for a version's pull request (Linux).

    python3 -P dev/hidden.py 1.15.0=/tmp/old/Streamerz 1.16.0=target/release/Streamerz

Each build is measured alone, with OBS connected (dev/fake_obs.py) and with only Kick on, in its own
folders, on the hidden display and on a private D-Bus with a stand-in tray: without a tray Streamerz
opens its window. The build needs STREAMERZ_VERSION set, a dev build always opens its window. It starts
twice, since the first start of a new profile does more. Takes about a minute and a half.
Needs dbus-run-session, python3-gi and Xvfb on :99.
"""
import argparse
import json
import os
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
import shutil
import socket
import subprocess
import sys
import tempfile
import threading
import time

ROOT = Path(__file__).resolve().parent.parent
CASES = {
    "alone": {},
    "OBS": {"obs": True},
    "Kick only": {"modules_off": ["twitch", "youtube", "tiktok", "obs"]},
}
WATCHER = """<node><interface name='org.kde.StatusNotifierWatcher'>
<method name='RegisterStatusNotifierItem'><arg type='s' direction='in'/></method>
<method name='RegisterStatusNotifierHost'><arg type='s' direction='in'/></method>
<property name='IsStatusNotifierHostRegistered' type='b' access='read'/>
<property name='ProtocolVersion' type='i' access='read'/>
<property name='RegisteredStatusNotifierItems' type='as' access='read'/>
</interface></node>"""


# Names no service folder, so nothing (portal, keyring...) is started next to the real desktop's.
BUS = """<!DOCTYPE busconfig PUBLIC "-//freedesktop//DTD D-Bus Bus Configuration 1.0//EN"
 "http://www.freedesktop.org/standards/dbus/1.0/busconfig.dtd">
<busconfig><type>session</type><listen>unix:tmpdir=/tmp</listen><auth>EXTERNAL</auth>
<policy context="default"><allow send_destination="*" eavesdrop="true"/><allow eavesdrop="true"/><allow own="*"/></policy>
</busconfig>"""


def free_port():
    with socket.socket() as probe:
        probe.bind(("127.0.0.1", 0))
        return probe.getsockname()[1]


def memory(pid):
    """The resident memory in MB: all of it, and the part that is its own (not pages of files, which the
    kernel can drop)."""
    values = dict(line.split(":", 1) for line in open(f"/proc/{pid}/status") if line.startswith(("VmRSS", "RssAnon")))
    return [int(values[key].split()[0]) / 1024 for key in ("VmRSS", "RssAnon")]


def ticks(pid):
    fields = open(f"/proc/{pid}/stat").read().rsplit(")", 1)[1].split()
    return int(fields[11]) + int(fields[12])


def measure(job):
    label, binary, case, display, seconds = job
    options = dict(CASES[case])
    # On this disk, not in /tmp (which is memory, where a program's pages count differently), with a copy of
    # the program for each run: pages that two running copies share are never given back.
    with tempfile.TemporaryDirectory(prefix="hidden-", dir=ROOT / "target") as folder:
        binary = shutil.copy2(binary, Path(folder) / "Streamerz")
        (Path(folder) / "streamerz").mkdir()
        obs_port = free_port()
        fake = None
        config = {"setup_completed": True, "updates": "ignore", "websockets": {"port": free_port()}}
        if options.pop("obs", False):
            config["obs"] = {"connections": [{
                "id": "c0000000-0000-4000-8000-000000000001", "name": "Test", "host": "127.0.0.1",
                "port": obs_port, "password": "", "version": 5, "autoConnect": True, "reconnect": True}]}
            fake = subprocess.Popen(
                [sys.executable, "-P", str(ROOT / "dev/fake_obs.py"), "--port", str(obs_port)],
                stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
            time.sleep(1)
        config.update(options)
        (Path(folder) / "streamerz/streamerz.json").write_text(json.dumps(config))
        env = dict(os.environ, DISPLAY=display, HOME=folder, XDG_CONFIG_HOME=folder,
                   XDG_CACHE_HOME=f"{folder}/cache", XDG_DATA_HOME=f"{folder}/data")
        for key in ("WAYLAND_DISPLAY", "STREAMERZ_CONFIG", "STREAMERZ_DEV"):
            env.pop(key, None)
        app = None
        try:
            for wait in (8, 20):
                if app:
                    app.terminate()
                    app.wait(15)
                app = subprocess.Popen([binary, "--hidden"], env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
                time.sleep(wait)
                if app.poll() is not None:
                    raise RuntimeError(f"{label}: exited with {app.returncode}")
            if subprocess.run(["pgrep", "-P", str(app.pid)], capture_output=True).stdout:
                raise RuntimeError(f"{label}: its window is open (a dev build?), so this isn't the hidden memory")
            if fake:
                links = subprocess.run(["ss", "-tnp", "state", "established"], capture_output=True, text=True).stdout
                if not any(f"pid={app.pid}," in line and f":{obs_port}" in line for line in links.splitlines()):
                    raise RuntimeError(f"{label}: OBS didn't connect")
            before = ticks(app.pid)
            time.sleep(seconds)
            cpu = (ticks(app.pid) - before) / os.sysconf("SC_CLK_TCK") / seconds * 100
            total, own = memory(app.pid)
            return f"| {label} | {case} | {total:.1f} MB | {own:.1f} MB | {cpu:.2f}% |"
        finally:
            for process in (app, fake):
                if process and process.poll() is None:
                    process.terminate()
                    process.wait(15)


def with_tray(work):
    """Runs `work` with a stand-in tray on this session's bus."""
    from gi.repository import Gio, GLib
    values = {"IsStatusNotifierHostRegistered": GLib.Variant("b", True), "ProtocolVersion": GLib.Variant("i", 0),
              "RegisteredStatusNotifierItems": GLib.Variant("as", [])}
    loop = GLib.MainLoop()
    failed = []

    def ready(*_):
        def run():
            try:
                work()
            except Exception as error:
                failed.append(error)
            finally:
                loop.quit()
        threading.Thread(target=run).start()

    def own(connection, _):
        connection.register_object(
            "/StatusNotifierWatcher", Gio.DBusNodeInfo.new_for_xml(WATCHER).interfaces[0],
            lambda *args: args[-1].return_value(None), lambda *args: values[args[-1]], None)

    Gio.bus_own_name(Gio.BusType.SESSION, "org.kde.StatusNotifierWatcher", 0, own, ready, None)
    loop.run()
    if failed:
        raise SystemExit(str(failed[0]))


def private_bus(script):
    """Runs `script` again, with the same arguments, on a D-Bus of its own."""
    with tempfile.TemporaryDirectory(prefix="streamerz-bus-") as folder:
        config = Path(folder) / "bus.conf"
        config.write_text(BUS)
        env = dict(os.environ, STREAMERZ_PRIVATE_BUS="1", XDG_RUNTIME_DIR=folder)
        env.pop("DBUS_SESSION_BUS_ADDRESS", None)
        return subprocess.call(["dbus-run-session", f"--config-file={config}", "--",
                                sys.executable, "-P", script, *sys.argv[1:]], env=env)


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("builds", nargs="+", metavar="LABEL=BINARY")
    parser.add_argument("--display", default=":99")
    parser.add_argument("--seconds", type=int, default=30, help="How long the CPU is watched")
    args = parser.parse_args()
    if os.environ.get("STREAMERZ_PRIVATE_BUS") != "1":
        raise SystemExit(private_bus(__file__))
    jobs = []
    for build in args.builds:
        label, binary = build.split("=", 1)
        jobs += [(label, str(Path(binary).resolve()), case, args.display, args.seconds) for case in CASES]

    def work():
        print("| Build | With | Hidden RSS | Of it its own | Idle CPU |\n|---|---|---|---|---|", flush=True)
        with ThreadPoolExecutor(6) as pool:
            for line in pool.map(measure, jobs):
                print(line, flush=True)

    with_tray(work)


if __name__ == "__main__":
    main()

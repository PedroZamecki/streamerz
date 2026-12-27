#!/usr/bin/env python3
"""Crashes a release build on purpose and checks that it comes back (Linux). About a minute.

    python3 -P dev/crash.py target/release/Streamerz [DISPLAY]

It runs hidden, in its own folder, with a pretend OBS, on the display and the private D-Bus of
dev/hidden.py. Each crash must bring a new Streamerz that is hidden too, whose server answers and that
connects to OBS again. After three in ten minutes it must stay closed, and so must one that was asked to
quit. The build needs STREAMERZ_VERSION set: a dev build never starts itself again.
"""
import json
import os
from pathlib import Path
import shutil
import signal
import socket
import subprocess
import sys
import tempfile
import time

sys.path.insert(0, str(Path(__file__).resolve().parent))
from hidden import ROOT, free_port, private_bus, with_tray


def running(binary):
    """The pid of the Streamerz of this folder, not one that is ending or a child of it."""
    for entry in Path("/proc").iterdir():
        try:
            if entry.name.isdigit() and os.readlink(entry / "exe") == str(binary):
                arguments = (entry / "cmdline").read_bytes().split(b"\0")
                if b"--frontend" not in arguments:
                    return int(entry.name), arguments
        except OSError:
            continue
    return None, []


def until(what, check, seconds=25):
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        if found := check():
            return found
        time.sleep(0.1)
    raise RuntimeError(f"FAILED: {what}")


def answers(port):
    with socket.socket() as probe:
        return probe.connect_ex(("127.0.0.1", port)) == 0


def linked(pid, port):
    links = subprocess.run(["ss", "-tnp", "state", "established"], capture_output=True, text=True).stdout
    return any(f"pid={pid}," in line and f":{port}" in line for line in links.splitlines())


def work():
    with tempfile.TemporaryDirectory(prefix="crash-", dir=ROOT / "target") as folder:
        binary = Path(shutil.copy2(sys.argv[1], Path(folder) / "Streamerz"))
        (Path(folder) / "streamerz").mkdir()
        port, obs = free_port(), free_port()
        (Path(folder) / "streamerz/streamerz.json").write_text(json.dumps({
            "setup_completed": True, "updates": "ignore", "websockets": {"port": port},
            "obs": {"connections": [{
                "id": "c0000000-0000-4000-8000-000000000001", "name": "Test", "host": "127.0.0.1", "port": obs,
                "password": "", "version": 5, "autoConnect": True, "reconnect": True}]}}))
        env = dict(os.environ, DISPLAY=sys.argv[2] if len(sys.argv) > 2 else ":99", HOME=folder, XDG_CONFIG_HOME=folder,
                   XDG_CACHE_HOME=f"{folder}/cache", XDG_DATA_HOME=f"{folder}/data")
        for key in ("WAYLAND_DISPLAY", "STREAMERZ_CONFIG", "STREAMERZ_DEV"):
            env.pop(key, None)
        quiet = {"stdout": subprocess.DEVNULL, "stderr": subprocess.DEVNULL}
        fake = subprocess.Popen([sys.executable, "-P", str(ROOT / "dev/fake_obs.py"), "--port", str(obs)], **quiet)

        def ready(pid):
            until("its server answers", lambda: answers(port))
            until("OBS is connected", lambda: linked(pid, obs))

        try:
            first = subprocess.Popen([str(binary), "--hidden"], env=env, **quiet)
            ready(first.pid)
            pid = first.pid
            for name in ("SIGSEGV", "SIGABRT", "SIGBUS"):
                began = time.monotonic()
                os.kill(pid, signal.Signals[name])
                if pid == first.pid:
                    first.wait(20)
                pid, arguments = until(f"it comes back after {name}",
                                       lambda old=pid: (found := running(binary))[0] not in (None, old) and found)
                ready(pid)
                if b"--hidden" not in arguments or b"--after-crash" not in arguments:
                    raise RuntimeError(f"FAILED: started with {arguments}")
                print(f"{name}: back and connected to OBS after {time.monotonic() - began:.1f} s", flush=True)
            reports = list(Path(folder).glob("**/logs/crash-*.txt"))
            print(f"{len(reports)} crash reports", flush=True)
            if len(reports) != 3:
                raise RuntimeError(f"FAILED: 3 crashes, {len(reports)} reports")
            # Not a fault: one that is only sent, and nobody watches for, doesn't end the program.
            os.kill(pid, signal.SIGABRT)
            until("the last one ends", lambda: running(binary)[0] is None)
            time.sleep(3)
            if running(binary)[0]:
                raise RuntimeError("FAILED: it came back a fourth time")
            print("A fourth crash: it stays closed")
            for marks in Path(folder).glob("**/logs/restarts"):
                marks.unlink()
            again = subprocess.Popen([str(binary), "--hidden"], env=env, **quiet)
            ready(again.pid)
            again.terminate()
            again.wait(20)
            time.sleep(3)
            if running(binary)[0]:
                raise RuntimeError("FAILED: it came back after it was asked to quit")
            print("Asked to quit: it stays closed")
        finally:
            fake.terminate()
            if left := running(binary)[0]:
                os.kill(left, signal.SIGKILL)
                time.sleep(0.5)


if __name__ == "__main__":
    if os.environ.get("STREAMERZ_PRIVATE_BUS") != "1":
        raise SystemExit(private_bus(__file__))
    with_tray(work)

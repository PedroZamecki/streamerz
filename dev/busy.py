#!/usr/bin/env python3
"""What a start and a busy chat cost two or more release builds, side by side (Linux).

    python3 -P dev/busy.py 1.15.0=/tmp/old/Streamerz 1.16.0=target/release/Streamerz

Each build runs hidden in its own folders on this disk (not /tmp, which is memory), with 30 commands and
messages sent through the development WebSocket; in the last case they run an action and a client hears it all. The builds take turns on one fast core, and the table
shows the median. CPU is the kernel's own count for every thread; "written" is what reached the disk.
Same private D-Bus and stand-in tray as dev/hidden.py. Needs STREAMERZ_VERSION set in the builds.
"""
import argparse
import importlib.util
import json
import os
from pathlib import Path
import shutil
import statistics
import subprocess
import sys
import tempfile
import threading
import time

ROOT = Path(__file__).resolve().parent.parent
spec = importlib.util.spec_from_file_location("hidden", ROOT / "dev/hidden.py")
hidden = importlib.util.module_from_spec(spec)
spec.loader.exec_module(hidden)

# name: people already saved, people talking, messages, whether each message is a long one that runs an action
# (which keeps a count) while a client listens to every event
CASES = {
    "new chat": (0, 25, 4000, False),
    "20,000 people saved": (20000, 500, 1500, False),
    "actions and a client": (0, 200, 1500, True),
}
LONG = " and it goes on for as long as the messages of people who have a lot to say, who are more than one thinks"
ACTION = {"id": "a0000000-0000-4000-8000-000000000001", "name": "Count", "enabled": True,
          "triggers": [{"id": "t", "type": 401, "enabled": True, "commandId": "c0000000-0000-4000-8000-000000000001"}],
          "subActions": [
              {"id": "s1", "type": 122, "enabled": True, "variableName": "hits", "destination": 0, "persisted": True,
               "source": 1, "value": "1"},
              {"id": "s2", "type": 123, "enabled": True, "variableName": "said", "value": "%user% said %rawInput%"},
              {"id": "s3", "type": 120, "enabled": True, "input": "%said%", "operation": 0, "value": "nothing",
               "subActions": [{"id": "s4", "type": 99901, "subActions": []}, {"id": "s5", "type": 99902, "subActions": [
                   {"id": "s6", "type": 123, "enabled": True, "variableName": "total", "value": "~hits~"}]}]}]}


class Socket:
    """Just enough of a WebSocket client."""

    def __init__(self, port):
        import socket
        self.s = socket.create_connection(("127.0.0.1", port), timeout=60)
        self.s.sendall(b"GET / HTTP/1.1\r\nHost: localhost\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n"
                       b"Sec-WebSocket-Key: MDEyMzQ1Njc4OWFiY2RlZg==\r\nSec-WebSocket-Version: 13\r\n\r\n")
        self.f = self.s.makefile("rb")
        while self.f.readline() not in (b"\r\n", b""):
            pass
        self.read()  # Hello

    def read(self):
        size = self.f.read(2)[1] & 127
        if size > 125:
            size = int.from_bytes(self.f.read(2 if size == 126 else 8), "big")
        return json.loads(self.f.read(size))

    def ask(self, **request):
        data = json.dumps(dict(request, id="b")).encode()
        size = bytes([128 | len(data)]) if len(data) < 126 else b"\xfe" + len(data).to_bytes(2, "big")
        self.s.sendall(b"\x81" + size + b"\0\0\0\0" + data)
        while True:
            answer = self.read()
            if answer.get("id") == "b":
                assert answer.get("status") == "ok", answer
                return answer

    def hear_all(self):
        """Subscribes to every event and reads them away, as a browser page does."""
        events = self.ask(request="GetEvents")["events"]
        self.ask(request="Subscribe", events=events)
        self.heard = 0

        def drain():
            while got := self.s.recv(1 << 16):
                self.heard += len(got)
        threading.Thread(target=drain, daemon=True).start()


def cpu(pid):
    """Milliseconds of CPU, all threads."""
    total = 0
    for task in Path(f"/proc/{pid}/task").iterdir():
        try:
            total += int((task / "schedstat").read_text().split()[0])
        except (FileNotFoundError, ProcessLookupError):
            pass
    return total / 1e6


def written(pid):
    return int(next(x for x in open(f"/proc/{pid}/io") if x.startswith("write_bytes")).split()[1]) / 1e6


def person(i):
    at = f"2026-11-{i % 28 + 1:02}T10:00:00-03:00"
    return {"id": str(i), "name": f"viewer{i}", "display": f"Viewer{i}", "type": "twitch", "channel": "",
            "firstMessage": at, "lastActive": at, "messages": i % 90 + 1, "activeSecs": i, "color": "#FF7F50"}


def fastest():
    """One of the fastest cores: on a processor with two kinds, a run that lands on the other isn't comparable."""
    def speed(cpu):
        try:
            return int(Path(f"/sys/devices/system/cpu/cpu{cpu}/cpufreq/cpuinfo_max_freq").read_text())
        except OSError:
            return 0
    return max(sorted(os.sched_getaffinity(0), reverse=True), key=speed)


def run(binary, case, display):
    saved, talking, messages, acting = CASES[case]
    folder = Path(tempfile.mkdtemp(prefix="busy-", dir=ROOT / "target"))
    # The same kind of copy for every build: how a file came to the disk changes how much of it is mapped.
    binary = shutil.copy2(binary, folder / "Streamerz")
    app = None
    try:
        (folder / "streamerz").mkdir()
        port = hidden.free_port()
        config = {"setup_completed": True, "updates": "ignore", "websockets": {"port": port, "autoStart": True},
                  "commands": [{"id": f"c{i:07}-0000-4000-8000-000000000001", "name": f"Command {i}", "enabled": True,
                                "commands": [f"!command{i}"], "command": f"!command{i}", "mode": 0, "sources": 1}
                               for i in range(30)]}
        if acting:
            config["actions"] = {"actions": [ACTION]}
        (folder / "streamerz/streamerz.json").write_text(json.dumps(config))
        if saved:
            (folder / "streamerz/community.json").write_text(
                json.dumps({"users": [person(i) for i in range(saved)], "credits": {}}, separators=(",", ":")))
        env = dict(os.environ, DISPLAY=display, HOME=str(folder), XDG_CONFIG_HOME=str(folder), STREAMERZ_DEV="1",
                   XDG_CACHE_HOME=f"{folder}/cache", XDG_DATA_HOME=f"{folder}/data")
        for key in ("WAYLAND_DISPLAY", "STREAMERZ_CONFIG"):
            env.pop(key, None)
        command = ["taskset", "-c", str(fastest()), binary, "--hidden"]
        # A version's first start does more, once: a backup.
        app = subprocess.Popen(command, env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        time.sleep(0.8)
        app.terminate()
        app.wait(20)
        begin = time.monotonic()
        app = subprocess.Popen(command, env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        while True:
            try:
                socket = Socket(port)
                break
            except OSError:
                if app.poll() is not None or time.monotonic() - begin > 20:
                    raise RuntimeError(f"{binary} did not start")
                time.sleep(0.002)
        ready = (time.monotonic() - begin) * 1000
        time.sleep(1.5)
        if acting:
            listener = Socket(port)
            listener.hear_all()
        start = cpu(app.pid)
        disk = written(app.pid)
        slowest = 0
        for i in range(messages):
            who = i * 7 % talking
            text = f"message number {i} of a busy chat, about as long as people write"
            if acting:
                text = f"!command0 {text}{LONG}"
            asked = time.monotonic()
            socket.ask(request="InjectChat", platform="twitch", user=f"Viewer{who}", userId=str(who),
                       text=text)
            slowest = max(slowest, time.monotonic() - asked)
        busy = (cpu(app.pid) - start) / messages * 1000
        subprocess.run(["sync", "-f", str(folder)])
        disk = written(app.pid) - disk
        total, own = hidden.memory(app.pid)
        app.terminate()
        app.wait(20)
        kept = json.loads((folder / "streamerz/community.json").read_text())["users"]
        expected = sum(person(i)["messages"] for i in range(saved)) + messages
        assert sum(u.get("messages", 0) for u in kept) == expected, "messages were lost"
        if acting:
            hits = json.loads((folder / "streamerz/streamerz.json").read_text())["globals"]["hits"]
            assert hits == messages, f"{hits} runs of {messages} were counted"
            assert listener.heard > messages * 1000, "the client heard little"
        return ready, start, busy, slowest * 1000, disk, total, own
    finally:
        if app and app.poll() is None:
            app.kill()
            app.wait()
        shutil.rmtree(folder)


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("builds", nargs="+", metavar="LABEL=BINARY")
    parser.add_argument("--display", default=":99")
    parser.add_argument("--rounds", type=int, default=5)
    args = parser.parse_args()
    if os.environ.get("STREAMERZ_PRIVATE_BUS") != "1":
        raise SystemExit(hidden.private_bus(__file__))
    builds = [build.split("=", 1) for build in args.builds]

    def work():
        found = {}
        for _ in range(args.rounds):
            for label, binary in builds:
                for case in CASES:
                    found.setdefault((case, label), []).append(run(str(Path(binary).resolve()), case, args.display))
        print("| Chat | Build | Start | CPU to start | CPU a message | Slowest message | Written | RSS after | Own |")
        print("|---|---|---:|---:|---:|---:|---:|---:|---:|")
        for (case, label), rounds in sorted(found.items(), key=lambda x: list(CASES).index(x[0][0])):
            r = [statistics.median(x) for x in zip(*rounds)]
            print(f"| {case} | {label} | {r[0]:.0f} ms | {r[1]:.0f} ms | {r[2]:.0f} us | {r[3]:.1f} ms "
                  f"| {r[4]:.1f} MB | {r[5]:.1f} MB | {r[6]:.1f} MB |")
    hidden.with_tray(work)


if __name__ == "__main__":
    main()

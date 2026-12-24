#!/usr/bin/env python3
"""What the window costs on Windows itself: processor, graphics card and draws a second.

    python -X utf8 dev/windows-cost.py Streamerz.exe [idle:PAGE | emotes:LINES | chat:A_SECOND | late | hidden]...

The program needs the `dev-ui` feature. Each run has settings of its own in a temporary folder. Clicks go through the
window's own input, so the mouse stays with whoever uses the computer; the window must stay in sight, since Windows
draws nothing for a covered one. Percent of one core; the card's busiest engine; "desktop" is dwm.exe.
"""
import json
import os
import shutil
import socket
import subprocess
import sys
import tempfile
import threading
import time
import uuid
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import harness

EMOTES = {"catJAM": "01F6MQ33FG000FFJ97ZB8MWV52", "NODDERS": "01F6MDFCSR0000WDA7ERT623YT",
          "peepoHey": "01F6NMMEER00015NVG2J8ZH77N", "COPIUM": "01F6ME7ADR0000WDA7ERT9H30R"}
COUNTERS = """$ProgressPreference='SilentlyContinue'
$p = Get-CimInstance Win32_PerfRawData_PerfProc_Process | Select-Object IDProcess,Name,PercentProcessorTime,WorkingSetPrivate,Timestamp_Sys100NS
$g = Get-CimInstance Win32_PerfRawData_GPUPerformanceCounters_GPUEngine | Select-Object Name,UtilizationPercentage,Timestamp_Sys100NS
@{p=$p;g=$g} | ConvertTo-Json -Compress -Depth 3"""


def counters():
    out = subprocess.run(["powershell", "-NoProfile", "-Command", COUNTERS], capture_output=True, text=True, check=True).stdout
    return json.loads(out)


def use(before, after, pid):
    """Percent of a core and of the card's busiest engine that `pid` took between two looks, and its own MB."""
    def one(look, key):
        return next((row for row in look["p"] if row["IDProcess"] == pid), {}).get(key) or 0
    ticks = max(1, one(after, "Timestamp_Sys100NS") - one(before, "Timestamp_Sys100NS"))
    cpu = 100 * (one(after, "PercentProcessorTime") - one(before, "PercentProcessorTime")) / ticks
    old = {row["Name"]: row for row in before["g"]}
    engines = [100 * (row["UtilizationPercentage"] - old[row["Name"]]["UtilizationPercentage"])
               / max(1, row["Timestamp_Sys100NS"] - old[row["Name"]]["Timestamp_Sys100NS"])
               for row in after["g"] if row["Name"].startswith(f"pid_{pid}_") and row["Name"] in old]
    return cpu, max(engines, default=0), one(after, "WorkingSetPrivate") / 1e6


def main():
    exe, scenarios = Path(sys.argv[1]).resolve(), sys.argv[2:] or ["idle:Settings", "idle:Chat", "emotes:12", "chat:20", "late", "hidden"]
    with socket.socket() as probe:
        probe.bind(("127.0.0.1", 0))
        harness.PORT = probe.getsockname()[1]
    name = "Streamerz cost " + uuid.uuid4().hex
    with tempfile.TemporaryDirectory(prefix="streamerz-cost-", ignore_cleanup_errors=True) as folder:
        home = Path(folder) / "streamerz"
        home.mkdir()
        (home / "streamerz.json").write_text(json.dumps({
            "start_hidden": False, "locale": "en_US", "theme": "dark", "desktop_colors": False, "updates": "ignore",
            "setup_completed": True, "instance_name": name, "websockets": {"port": harness.PORT}}))
        env = dict(os.environ, APPDATA=folder, LOCALAPPDATA=folder, STREAMERZ_DEV="1", STREAMERZ_DEV_PORT=str(harness.PORT))
        program = shutil.copy2(exe, Path(folder) / "Streamerz.exe")
        with (Path(folder) / "log").open("w") as log:
            app = subprocess.Popen([str(program), "--config", str(home / "streamerz.json")], env=env, stdout=log, stderr=log)
        try:
            for _ in range(200):
                try:
                    ws = harness.Ws(expected_name=name)
                    break
                except OSError:
                    time.sleep(.1)
            time.sleep(4)

            def ask(request, **more):
                return ws.ask({"request": request, "id": "cost", **more})

            def ui(do):
                return str(ask("StreamerzUi", do=do).get("result", ""))

            def press(words):
                found = [line for line in ui("find " + words).splitlines() if " at " in line]
                if found:
                    x, y = found[0].rsplit(" at ", 1)[1].split(",")
                    ui(f"press {x} {y}")
                    ui(f"release {x} {y}")

            window = int(ui("process"))
            desktop = next(row["IDProcess"] for row in counters()["p"] if row["Name"] == "dwm")

            def cost(what, seconds=6):
                before, drawn = counters(), int(ui("frames") or 0) if window else 0
                began = time.monotonic()
                time.sleep(seconds)
                drawn = (int(ui("frames") or 0) - drawn if window else 0) / (time.monotonic() - began)
                after = counters()
                parts = [(label, *use(before, after, pid)) for label, pid in (("window", window), ("program", app.pid), ("desktop", desktop)) if pid]
                print(f"{what:15}" + "".join(f" {label} {cpu:5.1f}% card {card:4.1f}% {own:4.0f} MB |" for label, cpu, card, own in parts) + f" {drawn:.1f} draws/s", flush=True)

            def inject(n, stream):
                a, b = list(EMOTES)[n % 4], list(EMOTES)[(n + 1) % 4]
                stream.ask({"request": "InjectChat", "id": "chat", "platform": "tiktok", "user": f"viewer{n % 40}", "text": f"{a} hello {n} {b}",
                            "args": {"emotes": [{"token": t, "url": f"https://cdn.7tv.app/emote/{EMOTES[t]}/2x.webp"} for t in (a, b)]}})

            for scenario in scenarios:
                kind, _, value = scenario.partition(":")
                if kind == "idle":
                    ui("page " + value)
                    time.sleep(7)
                    cost(scenario)
                elif kind in ("emotes", "chat"):
                    ask("SimulateChatConnection", platform="tiktok", state="connected", connected=True, status="connected")
                    ui("page Chat")
                    time.sleep(1.5)
                    press("Turn on chat history")
                    time.sleep(1)
                    # The click leaves the pointer over the list, which pauses it: move it to the header.
                    left, top = map(float, ui("windows").split(" at ")[1].split()[0].split(","))
                    ui(f"release {left + 500} {top + 20}")
                    if kind == "emotes":
                        for n in range(int(value or 12)):
                            inject(n, ws)
                        time.sleep(6)
                        cost(scenario)
                    else:
                        stop, other = threading.Event(), harness.Ws(expected_name=name)

                        def talk():
                            n = 0
                            while not stop.wait(1 / float(value)):
                                n += 1
                                inject(n, other)
                        talking = threading.Thread(target=talk)
                        talking.start()
                        time.sleep(4)
                        cost(scenario)
                        stop.set()
                        talking.join()
                    shot = Path.cwd() / f"cost-{exe.stem}-{kind}.png"
                    print("  picture:", ui(f"shot {shot}"))
                elif kind == "late":
                    # From asking for a page to having it: the window rests in between, as a person would leave it.
                    waits = []
                    for n in range(10):
                        time.sleep(1.2)
                        began = time.monotonic()
                        ui("page " + ("Backups" if n % 2 else "Settings"))
                        waits.append(1000 * (time.monotonic() - began))
                    print(f"late            median {sorted(waits)[5]:.0f} ms, worst {max(waits):.0f} ms")
                elif kind == "hidden":
                    ui("toggle")
                    window = 0
                    time.sleep(6)
                    cost(scenario)
            print("  told:", [line for line in (Path(folder) / "log").read_text(errors="replace").splitlines() if "WARN" in line or "ERR" in line or "FATAL" in line][-5:])
        finally:
            if app.poll() is None:
                app.terminate()
                app.wait(timeout=15)


if __name__ == "__main__":
    main()

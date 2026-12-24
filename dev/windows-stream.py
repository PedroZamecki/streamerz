#!/usr/bin/env python3
"""The Stream page beside a private OBS on Windows itself: does OBS's picture arrive and move, and what does it cost?

    python -X utf8 dev/windows-stream.py Streamerz.exe OBS_FOLDER [MODULE_FOLDER]

OBS_FOLDER is a copy of an installed OBS, never the installed one: it is made portable and its settings are written anew.
MODULE_FOLDER is a folder like %ProgramData%\\obs-studio\\plugins\\streamerz-obs (without it, the page asks for
screenshots). Two canvases with moving pages when Aitum Vertical is in that copy. The program needs `dev-ui`.
"""
import importlib.util
import json
import os
import shutil
import subprocess
import sys
import tempfile
import time
import uuid
from pathlib import Path

sys.path.append(sys.path.pop(0))
ROOT = Path(__file__).resolve().parent.parent
CONNECTION = "c0000000-0000-4000-8000-000000000001"


def load(name, filename):
    spec = importlib.util.spec_from_file_location(name, ROOT / "dev" / filename)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


harness, stream, cost = load("harness", "harness.py"), load("stream", "stream-cost.py"), load("cost", "windows-cost.py")


class Obs(stream.Obs):
    """The portable copy. Everything it is asked is as on Linux."""

    def __init__(self, folder, work, module, pages):
        port = stream.free_port()
        shutil.rmtree(folder / "config", ignore_errors=True)
        (folder / "portable_mode.txt").touch()
        vertical = (folder / "obs-plugins/64bit/vertical-canvas.dll").exists()
        stream.fixtures.settings(folder / "config", "vertical" if vertical else "stock", port)
        config = folder / "config/obs-studio"
        (config / "global.ini").write_text(f"[General]\nBrowserHWAccel=true\nLastVersion={32 << 24}\nEnableAutoUpdates=false\n")
        basic = config / "basic/profiles/Untitled/basic.ini"
        text = basic.read_text()
        for key, value in {"BaseCX": 1920, "BaseCY": 1080, "OutputCX": 1280, "OutputCY": 720, "FPSCommon": 30}.items():
            text = "\n".join(f"{key}={value}" if line.startswith(key + "=") else line for line in text.splitlines())
        basic.write_text(text + "\n")
        aitum = config / "plugin_config/vertical-canvas/config.json"
        aitum.write_text(aitum.read_text().replace('"width": 180', '"width": 1080').replace('"height": 320', '"height": 1920'))
        for old in ("obs-plugins/64bit/streamerz-obs.dll", "obs-plugins/64bit/streamerz-obs.pdb"):
            (folder / old).unlink(missing_ok=True)
        if module:
            shutil.copy2(module / "bin/64bit/streamerz-obs.dll", folder / "obs-plugins/64bit")
            if (module / "data").is_dir():
                shutil.copytree(module / "data", folder / "data/obs-plugins/streamerz-obs", dirs_exist_ok=True)
        self.log = (work / "obs.log").open("w")
        self.process = subprocess.Popen([str(folder / "bin/64bit/obs64.exe"), "--portable", "--multi", "--minimize-to-tray", "--disable-updater",
                                         "--disable-missing-files-check", "--disable-shutdown-check"],
                                        cwd=folder / "bin/64bit", stdout=self.log, stderr=self.log)
        self.port = port
        try:
            self.fill(pages, list(stream.PAGES), vertical, 4)
        except BaseException:
            self.stop()
            raise


def main():
    exe, obs_folder = Path(sys.argv[1]).resolve(), Path(sys.argv[2]).resolve()
    module = Path(sys.argv[3]).resolve() if len(sys.argv) > 3 else None
    if "program files" in str(obs_folder).lower():
        raise SystemExit("give a copy of OBS, not the installed one")
    label = "module" if module else "screenshots"
    port, name = stream.free_port(), "Streamerz stream " + uuid.uuid4().hex
    with tempfile.TemporaryDirectory(prefix="streamerz-stream-", ignore_cleanup_errors=True) as work:
        work = Path(os.path.realpath(work))
        pages = work / "pages"
        pages.mkdir()
        for page, shapes in stream.PAGES.items():
            (pages / page).write_text(stream.PAGE % shapes)
        home = work / "streamerz"
        home.mkdir()
        obs = app = None
        try:
            obs = Obs(obs_folder, work, module, pages.as_uri())
            (home / "streamerz.json").write_text(json.dumps({
                "start_hidden": False, "locale": "en_US", "theme": "dark", "desktop_colors": False, "updates": "ignore",
                "setup_completed": True, "instance_name": name, "websockets": {"port": port},
                "obs": {"connections": [{"id": CONNECTION, "name": "Bench", "host": "127.0.0.1", "port": obs.port, "password": "",
                                         "version": 5, "autoConnect": True, "reconnect": True}]}}))
            env = dict(os.environ, APPDATA=str(work), LOCALAPPDATA=str(work), STREAMERZ_DEV="1", STREAMERZ_DEV_PORT=str(port))
            program = shutil.copy2(exe, work / "Streamerz.exe")
            log = (work / "log").open("w")
            app = subprocess.Popen([str(program), "--config", str(home / "streamerz.json")], env=env, stdout=log, stderr=log)
            harness.PORT = port
            for _ in range(200):
                try:
                    ws = harness.Ws(expected_name=name)
                    break
                except OSError:
                    time.sleep(.1)
            time.sleep(3)

            def ui(do):
                return str(ws.ask({"request": "StreamerzUi", "id": "s", "do": do}).get("result", ""))

            ws.ask({"request": "StreamerzConnection", "id": "s", "kind": "obs_connection", "itemId": CONNECTION, "action": "connect"})
            window = int(ui("process"))
            desktop = next(row["IDProcess"] for row in cost.counters()["p"] if row["Name"] == "dwm")

            def measure(what, seconds=8):
                before, late, drawn, began = cost.counters(), obs.ask("GetStats"), int(ui("frames")), time.monotonic()
                time.sleep(seconds)
                drawn, now, after = (int(ui("frames")) - drawn) / (time.monotonic() - began), obs.ask("GetStats"), cost.counters()
                parts = [(who, *cost.use(before, after, pid)) for who, pid in (
                    ("window", window), ("program", app.pid), ("OBS", obs.process.pid), ("desktop", desktop))]
                print(f"{label:12}{what:10}" + "".join(f" {who} {cpu:5.1f}% card {card:4.1f}% |" for who, cpu, card, _ in parts)
                      + f" {drawn:.1f} draws/s, OBS late with {now['renderSkippedFrames'] - late['renderSkippedFrames']} frames", flush=True)

            ui("page Settings")
            time.sleep(7)
            measure("Settings")
            ui("page Stream")
            time.sleep(8)
            measure("Stream")
            for n in range(2):
                print("  picture:", ui(f"shot {Path.cwd() / f'stream-{label}-{n}.png'}"))
                time.sleep(.5)
            # OBS goes away and comes back: the page has to notice, and show the picture again by itself.
            print("  look at the screen now: both canvases must move", flush=True)
            time.sleep(10)
            obs.stop()
            time.sleep(4)
            print("  without OBS, the page says it comes back:", "comes back by itself" in ui("tree"), "; program alive:", app.poll() is None)
            print("  told:", [line for line in (work / "log").read_text(errors="replace").splitlines() if "WARN" in line or "ERR" in line or "picture" in line][-12:])
        except BaseException:
            for text in ("obs.log", "log"):
                if (work / text).exists():
                    print(text, (work / text).read_text(errors="replace")[-1500:], file=sys.stderr)
            raise
        finally:
            if app and app.poll() is None:
                app.terminate()
                app.wait(timeout=15)
            if obs and obs.process.poll() is None:
                obs.stop()


if __name__ == "__main__":
    main()

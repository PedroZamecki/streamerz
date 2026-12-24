#!/usr/bin/env python3
"""What the Stream page costs while OBS is live, on the real graphics card (Linux).

    python3 -P dev/stream-cost.py --module ../streamerz-obs/build/streamerz-obs.so LABEL=BINARY ...
    python3 -P dev/stream-cost.py LABEL=BINARY        # an OBS without the module

Each binary gets a private OBS (1080p, 30 frames, Aitum Vertical when it is installed) with full-screen
animated overlays on both canvases, recording in x264, and its own Streamerz, inside a compositor nobody
sees. Nothing of the streamer's is read or changed. The table has the CPU (percent of one core), the
graphics card's time, and OBS's own count of frames it was late with, on another page and on the Stream page.

The binaries need the development tools (`cargo build --profile fast --features dev-ui`, or a release build
with the same feature): a page is opened through them. Compare builds of one profile only.
--group uses the overlay in a folder instead of the test one. Needs sway, wtype and obs.
"""
import argparse
import importlib.util
import json
import math
import os
import re
from pathlib import Path
import shutil
import signal
import socket
import struct
import subprocess
import sys
import tempfile
import threading
import time
import urllib.error
import urllib.request
import wave

ROOT = Path(__file__).resolve().parent.parent
CONNECTION = "c0000000-0000-4000-8000-000000000001"
STORE = "aaaaaaaa-0000-4000-8000-000000000001"
# Repaints the whole page every frame, as an animated overlay does.
PAGE = """<!doctype html><meta charset=utf-8><style>html,body{margin:0;overflow:hidden;background:transparent}
canvas{display:block;width:100vw;height:100vh}</style><canvas></canvas><script>
const c=document.querySelector('canvas'),g=c.getContext('2d');c.width=innerWidth;c.height=innerHeight;
const n=%d;function draw(t){g.clearRect(0,0,c.width,c.height);for(let i=0;i<n;i++){g.fillStyle=`hsla(${i*37%%360},80%%,60%%,.6)`;
g.beginPath();g.arc(c.width*(.5+.45*Math.sin(t/900+i)),c.height*(.5+.45*Math.cos(t/1100+i*1.7)),12+i%%30,0,7);g.fill()}
requestAnimationFrame(draw)}requestAnimationFrame(draw)</script>"""
PAGES = {"sky.html": 160, "board.html": 40, "chat.html": 40, "alerts.html": 10}


def load(name, filename):
    spec = importlib.util.spec_from_file_location(name, ROOT / "dev" / filename)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


harness = load("harness", "harness.py")
fixtures = load("fixtures", "test-obs-outputs.py")


def free_port():
    with socket.socket() as probe:
        probe.bind(("127.0.0.1", 0))
        return probe.getsockname()[1]


def connect(port, seconds=40):
    harness.PORT = port
    end = time.monotonic() + seconds
    while True:
        try:
            return harness.Ws()
        except (OSError, EOFError):
            if time.monotonic() > end:
                raise
            time.sleep(0.2)


class Desktop:
    """A compositor of its own on the graphics card, with a keyboard so that a window can be in front."""

    def __init__(self, folder):
        runtime = Path(os.environ["XDG_RUNTIME_DIR"])
        before = set(runtime.glob("wayland-*"))
        config = folder / "sway.conf"
        config.write_text("output HEADLESS-1 resolution 1920x1080\ndefault_border none\n")
        env = dict(os.environ, WLR_BACKENDS="headless", WLR_LIBINPUT_NO_DEVICES="1", WLR_RENDERER="vulkan")
        for key in ("WAYLAND_DISPLAY", "DISPLAY", "SWAYSOCK"):
            env.pop(key, None)
        self.log = (folder / "sway.log").open("w")
        self.process = subprocess.Popen(["sway", "-c", str(config)], env=env, stdout=self.log, stderr=self.log)
        for _ in range(100):
            new = [p for p in set(runtime.glob("wayland-*")) - before if not p.name.endswith(".lock")]
            control = list(runtime.glob(f"sway-ipc.*.{self.process.pid}.sock"))
            if new and control:
                break
            time.sleep(0.1)
        else:
            raise RuntimeError("sway did not start")
        self.env = dict(os.environ, WAYLAND_DISPLAY=new[0].name, SWAYSOCK=str(control[0]), QT_QPA_PLATFORM="wayland")
        self.env.pop("DISPLAY", None)
        self.keyboard = subprocess.Popen(["wtype", "-s", "900000", "-k", "Shift_L"], env=self.env, stderr=subprocess.DEVNULL)

    def front(self, pid):
        subprocess.run(["swaymsg", "-q", f"[pid={pid}] fullscreen enable, focus"], env=self.env)

    def picture(self, path):
        subprocess.run(["grim", str(path)], env=self.env)

    def stop(self):
        for process in (self.keyboard, self.process):
            process.terminate()
            process.wait()


class Obs:
    def __init__(self, folder, desktop, module, page_url, pages, sounds=0):
        port = free_port()
        vertical = (fixtures.PLUGINS / "vertical-canvas").is_dir()
        fixtures.settings(folder, "vertical" if vertical else "stock", port)
        config = folder / "obs-studio"
        plugins = config / "plugins"
        plugins.unlink()
        plugins.mkdir()
        if vertical:
            shutil.copytree(fixtures.PLUGINS / "vertical-canvas", plugins / "vertical-canvas")
        if module:
            target = plugins / "streamerz-obs/bin/64bit"
            target.mkdir(parents=True)
            shutil.copy(module, target / "streamerz-obs.so")
        # The sizes of a real setup, and the card draws the browsers.
        (config / "global.ini").write_text(f"[General]\nBrowserHWAccel=true\nLastVersion={32 << 24}\n")
        basic = config / "basic/profiles/Untitled/basic.ini"
        text = basic.read_text()
        for key, value in {"BaseCX": 1920, "BaseCY": 1080, "OutputCX": 1280, "OutputCY": 720, "FPSCommon": 30,
                           "VBitrate": 6000, "x264Settings": ""}.items():
            text = "\n".join(f"{key}={value}" if line.startswith(key + "=") else line for line in text.splitlines())
        basic.write_text(text.replace("[SimpleOutput]", f"[SimpleOutput]\nFilePath={folder}\nRecQuality=Stream\nPreset=veryfast") + "\n")
        aitum = config / "plugin_config/vertical-canvas/config.json"
        aitum.write_text(aitum.read_text().replace('"width": 180', '"width": 1080').replace('"height": 320', '"height": 1920'))
        self.log = (folder / "obs.log").open("w")
        env = dict(desktop.env, XDG_CONFIG_HOME=str(folder), XDG_CACHE_HOME=str(folder / "cache"))
        for key in ("OBS_PLUGINS_PATH", "OBS_PLUGINS_DATA_PATH"):
            env.pop(key, None)
        self.process = subprocess.Popen(["obs", "--multi", "--disable-missing-files-check", "--disable-shutdown-check"],
                                        env=env, stdout=self.log, stderr=self.log)
        self.port = port
        try:
            self.fill(page_url, pages, vertical, sounds)
        except BaseException:
            # Nobody else knows of it yet: it would stay open.
            self.stop()
            raise

    def fill(self, page_url, pages, vertical, sounds):
        self.ws = connect(self.port)
        self.ws.ask({"op": 1, "d": {"rpcVersion": 1, "eventSubscriptions": 0}})
        scenes = [(None, "Overlay scene", 1920, 1080)]
        if vertical:
            canvas = None
            for _ in range(50):
                found = [c for c in self.ask("GetCanvasList")["canvases"] if c["canvasName"] != "Main"]
                if found:
                    canvas = found[0]["canvasUuid"]
                    break
                time.sleep(0.2)
            scenes.append((canvas, "Vertical overlay scene", 1080, 1920))
        for canvas, scene, width, height in scenes:
            where = {"canvasUuid": canvas} if canvas else {}
            self.ask("CreateScene", sceneName=scene, **where)
            for name in pages:
                self.ask("CreateInput", sceneName=scene, inputName=f"{Path(name).stem} {scene}", inputKind="browser_source",
                         inputSettings={"url": f"{page_url}/{name}", "width": width, "height": height}, **where)
        for n in range(sounds):
            # Louder and softer all the time, each in its own way: every meter moves.
            tone = Path(self.log.name).with_name(f"tone-{n}.wav")
            with wave.open(str(tone), "wb") as out:
                out.setparams((2, 2, 48000, 0, "NONE", ""))
                out.writeframes(b"".join(struct.pack("<hh", *[int(30000 * abs(math.sin(i / (3000 + 700 * n))) * math.sin(i / 20))] * 2)
                                         for i in range(96000)))
            self.ask("CreateInput", sceneName="Overlay scene", inputName=f"Tone {n}", inputKind="ffmpeg_source",
                     inputSettings={"local_file": str(tone), "looping": True})
        self.ask("SetCurrentProgramScene", sceneName="Overlay scene")
        if vertical:
            self.vendor("aitum-vertical-canvas", "switch_scene", scene="Vertical overlay scene")

    def ask(self, kind, /, **data):
        for _ in range(100):
            answer = self.ws.ask({"op": 6, "d": {"requestId": "x", "requestType": kind, "requestData": data}})["d"]
            if answer["requestStatus"].get("code") != 207:
                break
            time.sleep(0.2)
        if not answer["requestStatus"]["result"]:
            raise RuntimeError(f"{kind}: {answer['requestStatus']}")
        return answer.get("responseData") or {}

    def vendor(self, vendor, kind, /, **data):
        return self.ask("CallVendorRequest", vendorName=vendor, requestType=kind, requestData=data)

    def stop(self):
        self.process.terminate()
        try:
            self.process.wait(15)
        except subprocess.TimeoutExpired:
            self.process.kill()
            self.process.wait()


class App:
    def __init__(self, folder, desktop, binary, obs_port, http_port, group):
        port = free_port()
        home = folder / "streamerz"
        shutil.copytree(group, home / "groups" / STORE)
        settings = {
            "setup_completed": True, "start_hidden": False, "updates": "ignore", "locale": "en_US", "theme": "dark",
            "desktop_colors": False, "websockets": {"port": port},
            "http": {"autoStart": True, "address": "127.0.0.1", "port": http_port},
            "action_groups": {"Cost": {"store": STORE, "files": [
                {"name": str(p.relative_to(group))} for p in sorted(group.rglob("*")) if p.is_file()]}},
            "obs": {"connections": [{"id": CONNECTION, "name": "Cost", "host": "127.0.0.1", "port": obs_port,
                                     "password": "", "version": 5, "autoConnect": True, "reconnect": True}]}}
        # The name a release build looks for: it takes no other.
        (home / "streamerz.json").write_text(json.dumps(settings))
        program = shutil.copy2(binary, folder / "Streamerz")
        env = dict(desktop.env, XDG_CONFIG_HOME=str(folder), XDG_CACHE_HOME=str(folder / "app-cache"),
                   XDG_DATA_HOME=str(folder / "data"), STREAMERZ_DEV="1", STREAMERZ_DEV_PORT=str(port))
        self.desktop = desktop
        self.log = (folder / "app.log").open("w")
        self.process = subprocess.Popen([program, "--config", str(home / "streamerz.json")], env=env,
                                        stdout=self.log, stderr=self.log)
        try:
            self.ws, self.port = connect(port), port
        except BaseException:
            self.stop()
            raise

    def ask(self, **request):
        return self.ws.ask({**request, "id": "cost"})

    def ui(self, step):
        return self.ask(request="StreamerzUi", do=step).get("result")

    def open(self, page):
        for _ in range(60):
            if self.ui("currentpage") == page:
                return
            self.ui(f"page {page}")
            time.sleep(0.25)
        raise RuntimeError(f"{page} did not open. Is the binary built with --features dev-ui?")

    def press(self, words):
        """Clicks where these words are."""
        for _ in range(40):
            found = [line for line in str(self.ui(f"find {words.rstrip('!')}")).splitlines() if line.strip()]
            place = re.search(r" at (-?\d+),(-?\d+)$", found[0]) if found else None
            if place:
                break
            time.sleep(0.25)
        else:
            raise RuntimeError(f"{words!r} isn't on the page: {found}")
        for _ in range(2 if words[-1:] != "!" else 1):
            for step in ("press", "release"):
                self.ui(f"{step} {place[1]} {place[2]}")

    def talk(self, rate, stop):
        """A chat as busy as this many messages a second."""
        ws, n = connect(self.port), 0
        while not stop.wait(1 / rate):
            n += 1
            ws.ask({"request": "InjectChat", "id": "chat", "platform": ("twitch", "youtube", "kick")[n % 3],
                    "user": f"viewer{n % 40}", "text": f"message {n} with some words Kappa and a longer end of the line"})

    def connect(self, http_port):
        """A development build serves and connects to nothing by itself."""
        page = {"address": "127.0.0.1", "port": http_port, "autoStart": True}
        self.ask(request="StreamerzEditEntity", kind="server_http", json=json.dumps(page))
        for _ in range(50):
            try:
                urllib.request.urlopen(f"http://127.0.0.1:{http_port}/overlays/Cost/", timeout=2)
                break
            except urllib.error.HTTPError:
                break
            except OSError:
                time.sleep(0.1)
        else:
            raise RuntimeError("Streamerz does not serve the overlay")
        self.ask(request="StreamerzConnection", kind="obs_connection", itemId=CONNECTION, action="connect")

    def window(self):
        return int(subprocess.run(["pgrep", "-P", str(self.process.pid), "-f", "frontend"], capture_output=True,
                                  text=True).stdout.split()[0])

    def stop(self):
        self.process.terminate()
        try:
            self.process.wait(15)
        except subprocess.TimeoutExpired:
            self.process.kill()
            self.process.wait()


def tree(pid):
    """A process and everything it started."""
    children = {}
    for stat in Path("/proc").glob("[0-9]*/stat"):
        try:
            fields = stat.read_text().rsplit(")", 1)[1].split()
        except OSError:
            continue
        children.setdefault(int(fields[1]), []).append(int(stat.parent.name))
    found, look = [], [pid]
    while look:
        one = look.pop()
        found.append(one)
        look += children.get(one, [])
    return found


def used(pid):
    """Seconds of processor and of the graphics card a process took."""
    try:
        fields = Path(f"/proc/{pid}/stat").read_text().rsplit(")", 1)[1].split()
    except OSError:
        return 0.0, 0.0
    cpu = (int(fields[11]) + int(fields[12])) / os.sysconf("SC_CLK_TCK")
    clients = {}
    try:
        for info in Path(f"/proc/{pid}/fdinfo").iterdir():
            rows = dict(l.split(":", 1) for l in info.read_text().splitlines() if l.startswith("drm-"))
            if "drm-client-id" in rows and "drm-engine-render" in rows:
                clients[rows["drm-client-id"]] = int(rows["drm-engine-render"].split()[0]) / 1e9
    except OSError:
        pass
    return cpu, sum(clients.values())


def hitch(process):
    """Stops OBS for a few frames out of every ten, as a computer with too much to do."""
    while process.poll() is None:
        process.send_signal(signal.SIGSTOP)
        time.sleep(0.12)
        process.send_signal(signal.SIGCONT)
        time.sleep(0.25)


def measure(app, obs, seconds):
    window = app.window()
    groups = {"program": [app.process.pid], "window": tree(window)}
    known = set(groups["program"] + groups["window"])
    groups["helpers"] = [p for p in tree(app.process.pid) if p not in known]
    groups["OBS"] = tree(obs.process.pid)
    groups["desktop"] = [app.desktop.process.pid]
    before = {name: [used(p) for p in pids] for name, pids in groups.items()}
    late, start = obs.ask("GetStats"), time.monotonic()
    time.sleep(seconds)
    took, now = time.monotonic() - start, obs.ask("GetStats")
    row = {}
    for name, pids in groups.items():
        after = [used(p) for p in pids]
        row[name] = sum(max(0, a[0] - b[0]) for a, b in zip(after, before[name])) / took * 100
        row[name + " GPU"] = sum(max(0, a[1] - b[1]) for a, b in zip(after, before[name])) / took * 100
    row["frame"] = now["averageFrameRenderTime"]
    row["late"] = now["renderSkippedFrames"] - late["renderSkippedFrames"]
    row["dropped"] = now["outputSkippedFrames"] - late["outputSkippedFrames"]
    return row


def run(label, binary, options):
    # On this disk, not in /tmp: see dev/hidden.py.
    with tempfile.TemporaryDirectory(prefix="stream-cost-", dir=ROOT / "target") as name:
        folder = Path(name)
        group = options.group
        if not group:
            group = folder / "overlay"
            group.mkdir()
            for page, shapes in PAGES.items():
                (group / page).write_text(PAGE % shapes)
        pages = options.pages.split(",") if options.pages else list(PAGES)
        http = free_port()
        desktop = Desktop(folder)
        obs = app = None
        rows = []
        try:
            obs = Obs(folder, desktop, options.module, f"http://127.0.0.1:{http}/overlays/Cost", pages, options.sounds)
            app = App(folder, desktop, binary, obs.port, http, group)
            app.open("Accounts")
            app.connect(http)
            # The pages were asked for before the program that serves them was up.
            for item in obs.ask("GetInputList")["inputs"]:
                if item["inputKind"] == "browser_source":
                    obs.ask("PressInputPropertiesButton", inputName=item["inputName"], propertyName="refreshnocache")
            if options.view:
                app.ask(request="StreamerzCoreAction", domain="stream", action="studio.preview", itemId="",
                        value=json.loads(options.view))
            obs.ask("StartRecord")
            desktop.front(app.window())
            time.sleep(5)
            if options.hitch:
                threading.Thread(target=hitch, args=(obs.process,), daemon=True).start()
            for page in options.show.split(","):
                page, _, words = page.partition(":")
                app.open(page)
                for each in filter(None, words.split(">")):
                    app.press(each)
                quiet = threading.Event()
                if options.chat:
                    threading.Thread(target=app.talk, args=(options.chat, quiet), daemon=True).start()
                time.sleep(options.settle)
                row = measure(app, obs, options.seconds)
                quiet.set()
                rows.append((label, page, row))
                if options.pictures:
                    desktop.picture(Path(options.pictures) / f"{label}-{page}.png")
            for line in (folder / "app.log").read_text(errors="replace").splitlines():
                if "its picture here" in line:
                    print(line, flush=True)
            obs.ask("StopRecord")
        except BaseException:
            for log in ("obs.log", "app.log", "sway.log"):
                if (folder / log).exists():
                    print(log, (folder / log).read_text(errors="replace")[-1500:], file=sys.stderr)
            raise
        finally:
            for part in (app, obs, desktop):
                if part:
                    part.stop()
        return rows


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("builds", nargs="+", metavar="LABEL=BINARY")
    parser.add_argument("--module", type=Path, help="the Streamerz module OBS loads")
    parser.add_argument("--group", type=Path, help="a folder with the overlay's files")
    parser.add_argument("--pages", help="its pages to show, separated by commas")
    parser.add_argument("--show", default="Accounts,Stream", help="the pages of Streamerz measured, each with words to double-click there, or click once with a !: Overlays:sky!>Open!")
    parser.add_argument("--chat", type=float, help="this many chat messages a second meanwhile")
    parser.add_argument("--view", help='the preview settings, as {"mode": "raw", "fps": 5}')
    parser.add_argument("--sounds", type=int, default=0, help="this many sounds in the mixer")
    parser.add_argument("--hitch", action="store_true", help="hold OBS up again and again, so it is late and the page has to notice")
    parser.add_argument("--seconds", type=float, default=8)
    parser.add_argument("--settle", type=float, default=4)
    parser.add_argument("--pictures", help="a folder for a picture of each page")
    options = parser.parse_args()
    signal.signal(signal.SIGTERM, lambda *_: sys.exit(1))
    columns = ["program", "window", "helpers", "OBS", "window GPU", "helpers GPU", "OBS GPU", "desktop", "desktop GPU", "frame", "late", "dropped"]
    print("| Build | Page | " + " | ".join(columns) + " |\n|" + "---|" * (len(columns) + 2), flush=True)
    for build in options.builds:
        label, _, binary = build.partition("=")
        for _, page, row in run(label, Path(binary), options):
            cells = [f"{row[c]:.1f} ms" if c == "frame" else f"{row[c]}" if c in ("late", "dropped") else f"{row[c]:.1f}%"
                     for c in columns]
            print(f"| {label} | {page} | " + " | ".join(cells) + " |", flush=True)


if __name__ == "__main__":
    main()

#!/usr/bin/env python3
"""The face filters end to end: Streamerz, a real OBS and the real add-on, on a camera that shows a drawn head.

    DISPLAY=:99 python3 -P dev/test-face-module.py FOLDER [target/fast/Streamerz] [--out FOLDER]

FOLDER is a build of streamerz-obs with STREAMERZ_FACE and STREAMERZ_OBS_TEST (streamerz-face.so and drawn-camera.so).
OBS and Streamerz are private ones, with settings of their own in a temporary folder. No device is opened, and no
picture of a person is made or needed. It takes about a minute.
"""
import argparse
import base64
from collections import Counter
from contextlib import suppress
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
import uuid

from PIL import Image

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "dev"))
import harness  # noqa: E402

CONNECTION = "c0000000-0000-4000-8000-000000000001"
SMILE, FOUND, LOST = 99776, 99778, 99779


def free_port():
    with socket.socket() as probe:
        probe.bind(("127.0.0.1", 0))
        return probe.getsockname()[1]


def write(path, value):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(value if isinstance(value, str) else json.dumps(value))


def client(port, name=None):
    harness.PORT = port
    return harness.Ws(expected_name=name)


def obs_settings(config, build, port):
    # The version of the camera is one only the test's plugin has: without it, no source and no device.
    camera, scene = str(uuid.uuid4()), str(uuid.uuid4())
    write(config / "global.ini", "[General]\nBrowserHWAccel=false\n")
    write(config / "user.ini", "[General]\nFirstRun=true\n[Basic]\nProfile=Untitled\nProfileDir=Untitled\nSceneCollection=Untitled\n"
          "SceneCollectionFile=Untitled\n")
    write(config / "basic/profiles/Untitled/basic.ini", "[General]\nName=Untitled\n[Video]\nBaseCX=1280\nBaseCY=720\nOutputCX=640\nOutputCY=360\n"
          "FPSType=0\nFPSCommon=30\n")
    write(config / "basic/scenes/Untitled.json", {
        "name": "Untitled", "current_scene": "Scene", "current_program_scene": "Scene", "scene_order": [{"name": "Scene"}], "sources": [
            {"name": "Lens", "uuid": camera, "id": "v4l2_input", "versioned_id": "v4l2_input_v9", "settings": {}, "enabled": True},
            {"name": "Scene", "uuid": scene, "id": "scene", "versioned_id": "scene", "enabled": True, "settings": {"id_counter": 1, "items": [
                {"name": "Lens", "source_uuid": camera, "visible": True, "id": 1, "pos": {"x": 0, "y": 0}, "scale": {"x": 1, "y": 1}, "align": 5}]}}],
        "groups": [], "transitions": [], "modules": {}, "version": 2})
    write(config / "plugin_config/obs-websocket/config.json", {"server_enabled": True, "server_port": port, "auth_required": False,
                                                               "first_load": False, "alerts_enabled": False})
    for name in ("streamerz-face", "drawn-camera"):
        target = config / f"plugins/{name}/bin/64bit"
        target.mkdir(parents=True)
        shutil.copy(build / f"{name}.so", target)


class Obs:
    def __init__(self, folder, port):
        self.port = port
        env = dict(os.environ, DISPLAY=os.environ.get("DISPLAY", ":99"), QT_QPA_PLATFORM="xcb", HOME=str(folder), XDG_CONFIG_HOME=str(folder),
                   XDG_CACHE_HOME=f"{folder}/cache", XDG_DATA_HOME=f"{folder}/data")
        for key in ("WAYLAND_DISPLAY", "OBS_PLUGINS_PATH", "OBS_PLUGINS_DATA_PATH"):
            env.pop(key, None)
        self.log = (folder / "obs.log").open("a")
        self.process = subprocess.Popen(["obs", "--multi", "--disable-missing-files-check", "--disable-shutdown-check", "--disable-updater"],
                                        env=env, stdout=self.log, stderr=subprocess.STDOUT)
        deadline = time.monotonic() + 40
        while True:
            try:
                self.ws = client(port)
                break
            except OSError:
                if time.monotonic() > deadline or self.process.poll() is not None:
                    self.process.kill()
                    raise SystemExit("FAILED: the private OBS did not start")
                time.sleep(.2)
        self.ws.ask({"op": 1, "d": {"rpcVersion": 1, "eventSubscriptions": 0}})

    def request(self, kind, **data):
        while True:
            answer = self.ws.ask({"op": 6, "d": {"requestId": "x", "requestType": kind, "requestData": data}})["d"]
            if answer["requestStatus"].get("code") != 207:
                break
            time.sleep(.2)
        assert answer["requestStatus"]["result"], (kind, answer["requestStatus"])
        return answer.get("responseData") or {}

    def picture(self):
        return base64.b64decode(self.request("GetSourceScreenshot", sourceName="Scene", imageFormat="png")["imageData"].split(",")[1])

    def threads(self):
        """How many there are of each name, without the pool of Qt: it answers requests, and comes and goes with them."""
        names = Counter()
        for task in Path(f"/proc/{self.process.pid}/task").iterdir():
            with suppress(FileNotFoundError, ProcessLookupError):
                names[(task / "comm").read_text().strip()] += 1
        del names["Thread (pooled)"]
        return names


def author(binary, env, port, out, model):
    """Only the stdio tool can create, read and render this folder. No camera needed."""
    import select
    env = dict(env, STREAMERZ_URL=f"ws://127.0.0.1:{port}/")
    with subprocess.Popen([binary, "--mcp"], env=env, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                          text=True, encoding="utf-8") as proc:
        def call(op, fail=False, **args):
            params = {"name": "obs_face", "arguments": {"op": op, **args}}
            proc.stdin.write(json.dumps({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": params}) + "\n")
            proc.stdin.flush()
            assert select.select([proc.stdout], [], [], 15)[0], op
            reply = json.loads(proc.stdout.readline())
            result = reply["result"]
            assert result["isError"] == fail, (op, result["content"][0]["text"][:300])
            if fail:
                return
            if op == "render":
                image = next(b for b in result["content"] if b["type"] == "image")
                (out / "model.png").write_bytes(base64.b64decode(image["data"]))
                return
            return json.loads(result["content"][0]["text"])

        try:
            assert call("guide")["schema"]["properties"]["model"]
            art = {"id": "brass", "on": "eyes", "fit": True, "model": "glasses.glb"}
            files = {"glasses.glb": base64.b64encode(model.read_bytes()).decode()}
            look = call("write", name="Brass", art=art, files=files, create=True)["saved"]
            assert "Brass" in call("list")["own"]
            assert call("check", look=look)["valid"]
            call("write", name="Brass", art={"model": "../bad.glb"}, fail=True)
            call("write", name="Brass", art={"model": "bad.glb"}, files={"bad.glb": "AA=="}, fail=True)
            read = call("read", look=look)
            assert read["art"] == art and read["files"] == files
            call("render", look=look)
            print("ok   wrote, checked and rendered a GLB through obs_face, rejected two broken edits")
        finally:
            proc.terminate()
            try:
                proc.wait(5)
            except subprocess.TimeoutExpired:
                proc.kill()


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("build", type=Path)
    parser.add_argument("binary", nargs="?", type=Path, default=ROOT / "target/fast/Streamerz")
    parser.add_argument("--out", type=Path, default=ROOT / "target/face-module")
    parser.add_argument("--no-pointer", action="store_true", help="Press buttons through the window: a compositor without a screen has no mouse")
    parser.add_argument("--try-on", action="store_true", help="Use the window with the drawn camera and check that the stream stays unchanged")
    parser.add_argument("--author", type=Path, help="Write and render a GLB through MCP")
    args = parser.parse_args()
    out = args.out.resolve()
    out.mkdir(parents=True, exist_ok=True)
    port, obs_port = free_port(), free_port()
    name = "Streamerz face test " + uuid.uuid4().hex
    with tempfile.TemporaryDirectory(prefix="streamerz-face-") as scratch:
        folder = Path(scratch)
        obs_settings(folder / "obs-studio", args.build.resolve(), obs_port)
        write(folder / "app/fixture.json", {
            "setup_completed": True, "start_hidden": not args.try_on, "updates": "ignore", "instance_name": name, "websockets": {"port": port},
            "obs": {"connections": [{"id": CONNECTION, "name": "Test", "host": "127.0.0.1", "port": obs_port, "password": "", "version": 5,
                                     "autoConnect": True, "reconnect": True, "retryInterval": 1}]}})
        binary = Path(shutil.copy2(args.binary, folder / "Streamerz"))
        env = dict(os.environ, DISPLAY=os.environ.get("DISPLAY", ":99"), HOME=scratch, XDG_CONFIG_HOME=scratch, XDG_CACHE_HOME=f"{scratch}/cache",
                   XDG_DATA_HOME=f"{scratch}/data", STREAMERZ_DEV="1", STREAMERZ_DEV_PORT=str(port))
        env.pop("WAYLAND_DISPLAY", None)
        obs = Obs(folder, obs_port)
        with (out / "streamerz.log").open("w") as log:
            app = subprocess.Popen([str(binary), *([] if args.try_on else ["--hidden"]), "--config", str(folder / "app/fixture.json")], env=env, stdout=log, stderr=log)

        def until(what, check, seconds=15):
            began = time.monotonic()
            while not (found := check()):
                if time.monotonic() - began > seconds or app.poll() is not None:
                    raise SystemExit(f"FAILED: {what}")
                time.sleep(.1)
            print(f"ok   {what} ({time.monotonic() - began:.1f} s)", flush=True)
            return found

        try:
            ws = None
            for _ in range(200):
                try:
                    ws = client(port, name)
                    break
                except OSError:
                    time.sleep(.1)
            assert ws, "no Streamerz"

            def ask(request, **more):
                return ws.ask({"request": request, "id": "t", **more})

            def face(op, **more):
                return ask("StreamerzObsFace", op=op, **more)

            def runs(action):
                said = ask("StreamerzActionHistory", actionId=action, limit=50)
                return len(next(value for value in said.values() if isinstance(value, list)))

            def keys():
                return [layer["key"] for layer in face("status", camera="Lens").get("layers", [])]

            for number, code in enumerate((SMILE, FOUND, LOST), 1):
                saved = ask("StreamerzSave", what="action", item={
                    "id": f"a{number}", "name": f"Face {code}", "enabled": True, "subActions": [{"type": 1002, "value": "10", "enabled": True}],
                    "triggers": [{"id": f"t{number}", "type": code, "enabled": True}]})
                assert saved["status"] == "ok", saved
            ask("StreamerzConnection", kind="obs_connection", itemId=CONNECTION, action="connect")
            found = until("OBS is connected and has the add-on", lambda: (said := face("list")).get("addon") == "ready" and said, 30)
            assert found["cameras"] == ["Lens"], found
            if args.author:
                author(binary, env, port, out, args.author)
                assert not keys()
                return
            time.sleep(1)
            idle, plain = obs.threads(), obs.picture()
            (out / "off.png").write_bytes(plain)
            assert sum(runs(f"a{n}") for n in (1, 2, 3)) == 0, "with nothing on, nothing is heard"

            if args.try_on:
                def ui(command):
                    return ask("StreamerzUi", do=command).get("result", "")

                def mouse(*args):
                    return subprocess.run(["xdotool", *args], env=env, capture_output=True, text=True, timeout=5).stdout.strip()

                def window():
                    for candidate in mouse("search", "--onlyvisible", "--name", "Streamerz").split():
                        owner = mouse("getwindowpid", candidate)
                        if owner and Path(f"/proc/{owner}/exe").resolve() == binary:
                            return candidate
                    return None

                def button(label):
                    return next((e for e in json.loads(ui("bounds " + label) or "[]")
                                 if e["label"] == label and "Button" in e["role"] and e.get("enabled", True)), None)

                def click(label):
                    until(label, lambda: button(label))
                    time.sleep(.3)
                    e = button(label)
                    x, y = round(e["x"] + e["w"] / 2), round(e["y"] + e["h"] / 2)
                    if args.no_pointer:
                        ui(f"click {x} {y}")
                    else:
                        mouse("mousemove", str(x), str(y), "click", "1")  # "bounds" answers in screen coordinates

                def capture(stem):
                    # Only this test's window with the drawn camera. Dev screenshots omit camera pixels.
                    subprocess.run(["magick", "import", "-window", wid, str(out / (stem + ".png"))],
                                   env=env, check=True, timeout=5)

                wid = until("our own window", window)
                mouse("windowraise", wid, "windowfocus", wid, "windowsize", wid, "1100", "900")
                until("window ready", lambda: ui("pageready") == "true")
                assert ui("page Faces") == "ok"
                try:
                    until("camera ready", lambda: button("Turn on preview"))
                    time.sleep(.5)
                    capture("ready")
                    filters = obs.request("GetSourceFilterList", sourceName="Lens")
                    before = button("Dog")["y"]
                    click("Cat")
                    until("private preview", lambda: button("Stop preview"))
                    mouse("mousemove", "--window", wid, "50", "60")
                    until("separate stream button", lambda: button("Use on stream"), 6)
                    time.sleep(1)
                    capture("try-on")
                    (out / "scene.png").write_bytes(obs.picture())
                    assert not keys() and obs.request("GetSourceFilterList", sourceName="Lens") == filters
                    assert ask("StreamerzFaceView", camera="Lens", private_pipe=True)["status"] == "error"
                    assert face("try", look="dog").get("tried") == "dog"
                    assert not keys()
                    # A look stays where it was: the preview keeps its room.
                    assert (button("Dog") or {}).get("y") == before, "the looks moved"
                    click("Use on stream")
                    until("on stream", lambda: keys() == ["dog"])
                    time.sleep(1)
                    capture("used")
                    (out / "scene-used.png").write_bytes(obs.picture())
                    face("off")
                    click("Stop preview")
                    until("stopped", lambda: button("Turn on preview"))
                    time.sleep(.5)
                    capture("stopped")
                    assert not keys()
                    print("ok   no change to the camera in OBS")

                    def head(stem):
                        """The add-on draws it. A page without it is flat."""
                        def drawn():
                            capture(stem)
                            with Image.open(out / f"{stem}.png") as page:
                                return len(page.convert("RGB").crop((200, 130, 500, 430)).getcolors(1 << 20)) > 2000
                        until(f"the head is drawn, {stem}", drawn)

                    click("Make your own")
                    head("maker")
                    click("Cat")  # Opens the editor on a copy of it.
                    until("the editor", lambda: button("Save and use on stream"))
                    head("editor")
                    assert ui("page Chat") == "ok" and ui("page Faces") == "ok"
                    until("the page came back", lambda: button("Turn on preview") or button("Make your own") or button("Save"))
                    if button("Make your own"):
                        click("Make your own")
                    head("maker-again")
                    assert not keys()
                    return
                except BaseException:
                    capture("failed")
                    raise

            on = face("set", look="crown,shades", camera="Lens")
            assert on["status"] == "ok" and [layer["key"] for layer in on["layers"]] == ["crown", "shades"], on
            until("a face is found", lambda: face("status").get("facesSeen") == 1)
            until("the action for a face found runs", lambda: runs("a2"))
            (out / "on.png").write_bytes(obs.picture())
            until("the action for a smile runs", lambda: runs("a1"))
            until("the action for a face lost runs, and it is found again", lambda: runs("a3") and runs("a2") > 1, 20)
            cost = face("status")
            assert obs.threads().total() > idle.total(), (idle, obs.threads())
            print(f"     {cost['looksPerSecond']} looks a second, {cost['lookMicroseconds'] / 1000:.1f} ms each, {cost['processorPercent']}% of the processor")

            face("add", look="love", seconds=2)
            assert keys() == ["crown", "shades", "love+"], keys()
            until("one for 2 seconds goes by itself", lambda: keys() == ["crown", "shades"], 5)

            # A design of the user's goes into the gallery in OBS, and Streamerz finds it there by itself.
            assert face("write", name="Moon", art={"tone": {"gray": 1}})["status"] == "ok"
            kept = face("save_design", look="own:Moon", name="Moon rise")
            assert kept["status"] == "ok" and kept["design"] == "obs_moon_rise", kept
            until("the design is in the list, by its name", lambda: "Moon rise" in [look["name"] for look in face("list")["looks"]])
            assert Path(folder / "obs-studio/plugin_config/streamerz-face").is_dir()
            assert face("add", look="obs_moon_rise")["status"] == "ok"
            until("the design is on", lambda: keys() == ["crown", "shades", "obs_moon_rise"])
            time.sleep(.5)
            (out / "design.png").write_bytes(obs.picture())
            face("remove", look="obs_moon_rise")

            # What is behind the person. Only a real graphics card does it, and another says why not.
            for look in ("soft_room", "no_room"):
                said = face("add", look=look)
                if said["status"] == "ok":
                    time.sleep(1.5)
                    (out / f"{look}.png").write_bytes(obs.picture())
                    print(f"ok   {look}, over it {keys()}")
                    assert keys() == ["crown", "shades", look], keys()
                else:
                    assert "graphics card" in json.dumps(said), said
                    print("ok   this card can't, and says so")
            face("remove", look="no_room")

            # OBS keeps the looks in its scene collection, at once: a crash right after a change loses nothing.
            def saved():
                return (folder / "obs-studio/basic/scenes/Untitled.json").read_text()

            until("the looks are on disk while OBS runs", lambda: '"crown"' in saved().replace("\\", "") and "streamerz_face" in saved())
            before = runs("a2")
            obs.process.send_signal(signal.SIGKILL)
            obs.process.wait()
            until("Streamerz notices", lambda: face("status")["status"] == "error")
            obs = Obs(folder, obs_port)
            until("the looks are on again after OBS crashed", lambda: keys() == ["crown", "shades"], 60)
            until("the design is still in the gallery", lambda: "Moon rise" in [look["name"] for look in face("list")["looks"]])
            until("and the face is found", lambda: face("status").get("facesSeen") == 1)
            until("and its actions run again", lambda: runs("a2") > before, 20)

            assert face("off")["status"] == "ok"
            time.sleep(1.5)
            face("status")
            left = obs.threads()
            assert left.total() <= idle.total() + 1, f"threads left: {left - idle}, gone: {idle - left}"
            heard = [runs(f"a{n}") for n in (1, 2, 3)]
            time.sleep(8.5)
            assert heard == [runs(f"a{n}") for n in (1, 2, 3)], "off, and still heard"
            print("ok   off: no thread, and no word in a whole round of the head")
            assert not face("status")["layers"]

            until("off, and gone from the scene collection", lambda: "streamerz" not in saved().lower())
            obs.process.terminate()
            code = obs.process.wait(20)
            assert code == 0, f"OBS ended with {code}"
            print("ok   OBS closes cleanly, with nothing of it in the scene collection")
            print(f"ok: pictures in {out}")
        except BaseException:
            shutil.copy(folder / "obs.log", out / "obs.log")
            raise
        finally:
            for process in (app, obs.process):
                if process.poll() is None:
                    process.terminate()
                    try:
                        process.wait(10)
                    except subprocess.TimeoutExpired:
                        process.kill()


if __name__ == "__main__":
    main()

#!/usr/bin/env python3
"""Checks what the Streamerz module for OBS does inside a real, private OBS.

Run with env -u WAYLAND_DISPLAY DISPLAY=:99 python3 -P dev/test-obs-module.py MODULE.so
It starts its own OBS (own settings, nothing of the streamer's) with Aitum Vertical when it is installed,
and checks the picture and the sound levels in shared memory, Aitum's lists and the transitions.
"""
import importlib.util
import json
import math
import mmap
import os
from pathlib import Path
import shutil
import socket
import struct
import subprocess
import sys
import tempfile
import time
import wave

HERE = Path(__file__).parent


def load(name, filename):
    spec = importlib.util.spec_from_file_location(name, HERE / filename)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def check(ok, what):
    print("PASS" if ok else "FAIL", what, flush=True)
    if not ok:
        raise SystemExit(1)


class Obs:
    def __init__(self, folder, module, case, fixtures, harness, port):
        harness.PORT = port
        fixtures.settings(folder, case, port)
        plugins = folder / "obs-studio/plugins"
        plugins.unlink()
        if fixtures.PLUGINS.is_dir():
            for source in fixtures.PLUGINS.iterdir():
                if not source.name.startswith("streamerz"):
                    shutil.copytree(source, plugins / source.name)
        target = plugins / "streamerz-obs/bin/64bit"
        target.mkdir(parents=True)
        shutil.copy(module, target / "streamerz-obs.so")
        env = dict(os.environ, DISPLAY=os.environ.get("DISPLAY", ":99"), QT_QPA_PLATFORM="xcb", XDG_CONFIG_HOME=str(folder))
        for key in ("WAYLAND_DISPLAY", "OBS_PLUGINS_PATH", "OBS_PLUGINS_DATA_PATH"):
            env.pop(key, None)
        self.log = folder / "obs.log"
        self.process = subprocess.Popen(
            ["obs", "--multi", "--disable-missing-files-check", "--disable-shutdown-check"], env=env,
            stdout=self.log.open("w"), stderr=subprocess.STDOUT)
        deadline = time.monotonic() + 30
        while True:
            try:
                self.ws = harness.Ws()
                break
            except OSError:
                if time.monotonic() > deadline or self.process.poll() is not None:
                    self.process.kill()
                    raise RuntimeError("The private OBS did not start:\n" + self.log.read_text()[-4000:])
                time.sleep(0.2)
        self.ws.ask({"op": 1, "d": {"rpcVersion": 1, "eventSubscriptions": 0}})

    def request(self, kind, /, **data):
        deadline = time.monotonic() + 30
        while True:
            answer = self.ws.ask({"op": 6, "d": {"requestId": "x", "requestType": kind, "requestData": data}})["d"]
            status = answer["requestStatus"]
            if status.get("code") != 207 or time.monotonic() > deadline:
                break
            time.sleep(0.25)
        if not status["result"]:
            raise RuntimeError(f"{kind}: {status}")
        return answer.get("responseData") or {}

    def module(self, kind, /, **data):
        return self.request("CallVendorRequest", vendorName="streamerz", requestType=kind,
                            requestData=data)["responseData"]

    def stop(self):
        try:
            self.ws.s.close()
        except AttributeError:
            pass
        self.process.terminate()
        try:
            return self.process.wait(timeout=15)
        except subprocess.TimeoutExpired:
            self.process.kill()
            self.process.wait()
            return None


class Picture:
    def __init__(self, view):
        self.view = view
        self.path = Path("/dev/shm") / view["name"].lstrip("/")
        with self.path.open("r+b") as file:
            self.memory = mmap.mmap(file.fileno(), 0)
        self.asked = 0

    def ask(self):
        self.asked += 1
        struct.pack_into("<Q", self.memory, 16, self.asked)

    def seq(self):
        return struct.unpack_from("<Q", self.memory, 24)[0]

    def next(self):
        self.seen = self.seq() + 1
        self.ask()
        deadline = time.monotonic() + 3
        while self.seq() < self.seen:
            if time.monotonic() > deadline:
                raise RuntimeError("No picture came")
            time.sleep(0.001)

    def half(self):
        return 64 + self.seq() % 2 * self.view["stride"] * self.view["height"]

    def pixel(self, x, y):
        blue, green, red, _ = self.memory[self.half() + y * self.view["stride"] + x * 4:][:4]
        return red, green, blue


def view(obs):
    scene = obs.request("GetSceneList")["scenes"][0]["sceneUuid"]
    check(obs.module("view_open", sceneUuid=scene, maxEdge=8)["state"] == "invalid", "a view too small is refused")
    check(obs.module("view_open", sceneUuid="nothing", maxEdge=160)["state"] == "no_scene", "an unknown scene is refused")
    opened = obs.module("view_open", sceneUuid=scene, maxEdge=160)
    check((opened["state"], opened["width"], opened["height"]) == ("ready", 160, 90), "a view opens at the size asked")
    picture = Picture(opened)
    check(oct(picture.path.stat().st_mode)[-3:] == "600", "only this user can open the picture")
    picture.next()
    picture.next()
    # The fixture's colour source, 0xFF333FD9 in OBS's ABGR.
    wanted = tuple((4281532569 >> shift) & 255 for shift in (0, 8, 16))
    check(all(abs(a - b) <= 2 for a, b in zip(picture.pixel(80, 45), wanted)),
          f"the picture has the scene's colours {picture.pixel(80, 45)} {wanted}")
    first = picture.seq()
    for _ in range(100):
        picture.ask()
        time.sleep(0.02)
    rate = (picture.seq() - first) / 2
    time.sleep(0.3)
    check(rate >= 8, f"pictures follow OBS's frames ({rate:.0f}/s of 10)")
    still = picture.seq()
    time.sleep(0.5)
    check(picture.seq() == still, "nothing is drawn unless asked")
    check(obs.module("view_close", name=opened["name"])["state"] == "ready", "a view closes")
    time.sleep(0.5)
    check(not picture.path.exists(), "a closed view leaves no memory behind")
    for _ in range(6):
        obs.module("view_open", sceneUuid=scene, maxEdge=64)
    check(obs.module("view_open", sceneUuid=scene, maxEdge=64)["state"] == "busy", "views are limited")


def textures(obs, folder):
    """Handing the picture over on the graphics card, where this one can."""
    scene = obs.request("GetSceneList")["scenes"][0]["sceneUuid"]
    (folder / "file").write_text("")
    opened = obs.module("view_open", sceneUuid=scene, maxEdge=160, socket=str(folder / "file"))
    check(opened["state"] == "ready" and "slots" not in opened, "what isn't a socket gets nothing, and the view still opens")
    obs.module("view_close", name=opened["name"])
    path = folder / "door"
    with socket.socket(socket.AF_UNIX) as door:
        door.bind(str(path))
        door.listen()
        door.settimeout(2)
        opened = obs.module("view_open", sceneUuid=scene, maxEdge=160, socket=str(path))
        check(opened["state"] == "ready", "a view opens with a socket")
        if "slots" not in opened:
            print("   --  this graphics card shares no textures: through memory")
        else:
            line, _ = door.accept()
            mark, files, _, _ = socket.recv_fds(line, 1, 8)
            alike = len({os.fstat(f).st_ino for f in files}) == opened["slots"] == 3
            check(mark == b"S" and alike and opened["rowBytes"] >= 640, "three textures arrive")
            for file in files:
                os.close(file)
            line.close()
    picture = Picture(opened)
    picture.next()
    picture.next()
    check(picture.seq() >= 2, "and pictures come")
    obs.module("view_close", name=opened["name"])


def levels(obs, folder):
    """The sound levels in shared memory."""
    with wave.open(str(folder / "tone.wav"), "wb") as tone:
        tone.setparams((1, 2, 48000, 0, "NONE", ""))
        tone.writeframes(b"".join(struct.pack("<h", int(16000 * math.sin(i / 20))) for i in range(48000)))
    obs.request("CreateInput", sceneName="Scene", inputName="Tone", inputKind="ffmpeg_source",
                inputSettings={"local_file": str(folder / "tone.wav"), "looping": True})
    uuid = next(i["inputUuid"] for i in obs.request("GetInputList")["inputs"] if i["inputName"] == "Tone")
    check(obs.module("levels_open", inputs=[])["state"] == "invalid", "levels of nothing are refused")
    check(obs.module("levels_open", inputs=[{"uuid": "gone"}])["state"] == "no_input", "an input that is gone is told")
    for _ in range(5):
        opened = obs.module("levels_open", inputs=[{"uuid": uuid}, {"uuid": "gone"}])
    check(opened["state"] == "ready" and opened["count"] == 2, f"levels open, the newest in place of the oldest {opened}")
    path = Path("/dev/shm") / opened["name"].lstrip("/")
    with path.open("r+b") as file:
        memory = mmap.mmap(file.fileno(), 0)
    check(struct.unpack_from("<2I", memory) == (0x4C565A53, 2) and len(list(Path("/dev/shm").glob("streamerz-levels-*"))) >= 4,
          "each reader has its own")

    def read(n=0):
        struct.pack_into("<Q", memory, 16, struct.unpack_from("<Q", memory, 16)[0] + 1)
        return struct.unpack_from("<I4f", memory, 64 + 32 * n)

    time.sleep(1)
    first = read()
    check(-14 < first[1] < -4 and first[1:3] == first[1:3] and first[3] > -9, f"a tone has its level {first}")
    check(first[1] == first[2] and first[3] == first[4], "one channel fills both sides")
    check(read(1)[0] == 0 and read(1)[1] < -200, "a missing input is silent")
    time.sleep(0.5)
    check(read()[0] > first[0] + 3, "and it keeps moving")
    obs.request("SetInputMute", inputName="Tone", inputMuted=True)
    time.sleep(0.5)
    check(read()[1] < -60, f"a muted one is silent {read()}")
    deadline = time.monotonic() + 4
    while time.monotonic() < deadline:
        read()
        time.sleep(0.05)
    check(path.exists(), "they stay while they are read")
    check(len(list(Path("/dev/shm").glob("streamerz-levels-*"))) == 1, "and those nobody reads are gone")
    time.sleep(5.5)
    check(not path.exists(), "then these too")
    obs.request("RemoveInput", inputName="Tone")


def transitions(obs):
    def names():
        return sorted(t["name"] for t in obs.module("transitions")["transitions"])

    before, current = names(), obs.request("GetCurrentSceneTransition")["transitionName"]
    settings = {"path": "/tmp/none.webm", "transition_point": 700, "tp_type": 0}
    added = obs.module("transition_set", name="Ocean stinger", kind="obs_stinger_transition", settings=settings)
    check(added["state"] == "ready" and added["settings"]["transition_point"] == 700, f"a stinger is added {added}")
    check(names() == sorted(before + ["Ocean stinger"]), f"OBS lists it {names()}")
    check(obs.request("GetCurrentSceneTransition")["transitionName"] == current, "the streamer's own transition stays picked")
    changed = obs.module("transition_set", name="Ocean stinger", settings={"transition_point": 900})
    check(changed["settings"]["transition_point"] == 900 and changed["settings"]["path"] == settings["path"],
          "a stinger is changed, keeping the rest")
    check(obs.module("transition_set", name="Ocean stinger", kind="fade_transition")["state"] == "conflict", "its kind stays")
    check(obs.module("transition_set", name="Other", kind="made_up")["state"] == "invalid", "an unknown kind is refused")
    check(obs.module("transition_set", name="Nothing")["state"] == "no_transition", "a missing one is not made without a kind")
    check(obs.module("transition_set", name=current, settings={})["state"] == "conflict", "OBS's own are kept")
    check(obs.module("transition_remove", name="Nothing")["state"] == "no_transition", "removing a missing one says so")
    gone = obs.module("transition_remove", name="Ocean stinger")
    check(gone["state"] == "ready" and names() == before, f"it is removed {gone} {names()}")
    check(obs.request("GetCurrentSceneTransition")["transitionName"] == current, "and the pick is still theirs")
    obs.request("GetSceneList")


def aitum(obs, case):
    if case == "stock":
        check(obs.module("aitum_refresh")["state"] == "no_list", "without Aitum there is no list to fill")
        return
    deadline = time.monotonic() + 10
    canvas = None
    while canvas is None and time.monotonic() < deadline:
        canvas = next((c for c in obs.request("GetCanvasList")["canvases"] if c["canvasName"] != "Main"), None)
        time.sleep(0.2)
    check(canvas is not None, "Aitum made its canvas")
    for name in ("Vertical Game", "Vertical Chat"):
        obs.request("CreateScene", sceneName=name, canvasUuid=canvas["canvasUuid"])
    first = obs.module("aitum_refresh")
    check(first["state"] == "ready" and first["changed"] >= 2, f"Aitum's list gets the new scenes {first}")
    check(obs.module("aitum_refresh")["changed"] == 0, "and never twice")
    obs.request("SetSceneName", sceneName="Vertical Chat", newSceneName="Vertical Talk", canvasUuid=canvas["canvasUuid"])
    check(obs.module("aitum_refresh")["changed"] == 1, "a new name takes the old one's row")
    obs.request("RemoveScene", sceneName="Vertical Talk", canvasUuid=canvas["canvasUuid"])
    time.sleep(0.3)
    check(obs.module("aitum_refresh")["changed"] == 0, "Aitum follows a removed one by itself")
    vertical_transitions(obs, canvas)


def vertical_transitions(obs, canvas):
    size = {"width": canvas["canvasVideoSettings"]["baseWidth"], "height": canvas["canvasVideoSettings"]["baseHeight"]}

    def ask(kind="", /, **data):
        return obs.module("vertical_transition" + (kind or "s"), **size, **data)

    def names(answer):
        return [t["name"] for t in answer["transitions"]]

    wide = {"path": "/tmp/wide.webm", "transition_point": 700, "tp_type": 0}
    obs.module("transition_set", name="Ocean stinger", kind="obs_stinger_transition", settings=wide)
    first = ask()
    before, current = names(first), first["current"]
    check(first["state"] == "ready" and "Ocean stinger" not in before and current, f"Aitum's list is read {first}")
    added = ask("_set", name="Ocean stinger", settings={"path": "/tmp/tall.webm"})
    check(added["state"] == "ready" and names(added) == before + ["Ocean stinger"], f"OBS's stinger is added to it {added}")
    check(added["current"] == current, "the vertical pick stays")
    main = next(t for t in obs.module("transitions")["transitions"] if t["name"] == "Ocean stinger")
    check(main["settings"]["path"] == wide["path"], "OBS's own keeps its film")
    used = ask("_set", name="Ocean stinger", use=True)
    check(used["state"] == "ready" and used["current"] == "Ocean stinger" and len(names(used)) == len(before) + 1,
          "it is picked, and not added twice")
    scene = next(s for s in obs.request("GetSceneList", canvasUuid=canvas["canvasUuid"])["scenes"]
                 if s["sceneName"] == "Vertical Game")["sceneUuid"]
    own = ask("_scene", sceneUuid=scene, name="Ocean stinger", ms=900)
    check(own["scenes"] == [{"sceneUuid": scene, "transition": "Ocean stinger", "ms": 900}], f"a vertical scene has its own {own}")
    check(ask("_scene", sceneUuid=scene, name="")["scenes"] == [], "and lets it go")
    check(ask("_scene", sceneUuid=scene, name="Nowhere")["state"] == "no_transition", "an unknown one is refused")
    check(ask("_scene", sceneUuid=obs.request("GetSceneList")["scenes"][0]["sceneUuid"], name="")["state"] == "no_scene",
          "a scene of OBS's own canvas is refused")
    alone = ask("_set", name="Tall only", kind="obs_stinger_transition", settings={"path": "/tmp/tall.webm"})
    check(alone["state"] == "ready" and alone["current"] == "Ocean stinger", f"one OBS doesn't have is made by its kind {alone}")
    check(ask("_set", name="Tall only", kind="slide_transition", settings={})["state"] == "conflict", "its kind stays")
    ask("_remove", name="Tall only")
    ask("_set", name=current, use=True)
    check(ask("_set", name="Nowhere", use=True)["state"] == "no_transition", "one OBS doesn't have is refused")
    check(ask("_remove", name=current)["state"] == "conflict", "Aitum's own are kept")
    gone = ask("_remove", name="Ocean stinger")
    check(gone["state"] == "ready" and names(gone) == before, f"it is removed {gone}")
    check(obs.module("vertical_transitions", width=7, height=9)["state"] == "no_canvas", "another size has no canvas")


def main():
    module = Path(sys.argv[1]).resolve()
    fixtures, harness = load("fixtures", "test-obs-outputs.py"), load("harness", "harness.py")
    cases = ["stock", "levels"] + [c for c in ("vertical",) if (fixtures.PLUGINS / "vertical-canvas").is_dir()]
    if len(sys.argv) > 2:
        cases = sys.argv[2:]
    else:
        # Each case is an OBS of its own: they run at the same time.
        runs = [subprocess.Popen([sys.executable, "-P", __file__, str(module), case], stdout=subprocess.PIPE,
                                 stderr=subprocess.STDOUT, text=True) for case in cases]
        for run in runs:
            print(run.communicate()[0], end="")
        raise SystemExit(any(run.returncode for run in runs))
    case = cases[0]
    print("==", case, flush=True)
    with tempfile.TemporaryDirectory(prefix="streamerz-obs-module-") as scratch:
        with socket.socket() as probe:
            probe.bind(("127.0.0.1", 0))
            port = probe.getsockname()[1]
        obs = Obs(Path(scratch), module, "stock" if case == "levels" else case, fixtures, harness, port)
        try:
            version = obs.module("version")
            check(version["version"] >= 4 and version["view"] and version["transitions"], f"the module answers {version}")
            if case == "levels":
                levels(obs, Path(scratch))
            else:
                aitum(obs, case)
            if case == "stock":
                textures(obs, Path(scratch))
                view(obs)
                transitions(obs)
        except BaseException:
            print(obs.log.read_text()[-3000:])
            raise
        finally:
            code = obs.stop()
        check(code == 0, f"OBS closes cleanly ({code})")
        # OBS 33 leaves one block of its own, with or without the module. The log file has the last line.
        ending = sorted((Path(scratch) / "obs-studio/logs").iterdir())[-1].read_text().rstrip().splitlines()[-1]
        check(int(ending.rsplit(":", 1)[1]) <= 1, "and leaves no memory behind")


if __name__ == "__main__":
    main()

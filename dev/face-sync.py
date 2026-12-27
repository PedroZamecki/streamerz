#!/usr/bin/env python3
"""Whether the voice stays with the lips under a face filter: a real OBS records it, and the recording is measured.

    python3 -P dev/face-sync.py FOLDER [target/fast/Streamerz] [--out FOLDER] [--on card|processor] [--fps 30] [--camera 30]
    python -X utf8 dev/face-sync.py FOLDER Streamerz.exe --obs A_COPY_OF_OBS [--fps 30] [--camera 30]      on Windows

FOLDER is a build of streamerz-obs with STREAMERZ_FACE and STREAMERZ_OBS_TEST. OBS, Streamerz, the sound server and the
compositor are private ones that end with it. OBS's own camera and microphone sources run, over a pretend webcam and a
pretend microphone: no device is opened and nothing is heard. At every whole second the drawn head opens its mouth, a
corner of the picture flashes and the microphone beeps. The same sound goes to a second track as the game's.

`card` tracks on the graphics card, where nothing is held back. `processor` has no card, so the camera is shown later
and the voice must wait as long, to the sample. About 75 seconds. The recording stays in --out.

On Windows, or with --plugin, the camera and the sounds are sources of the test's own plugin (drawn-camera). The copy of
OBS gets settings of its own and opens in the tray.
"""
import argparse
import array
import importlib.util
import json
import math
import os
from pathlib import Path
import random
import shutil
import signal
import statistics
import subprocess as sp
import sys
import tempfile
import time
import uuid
import wave

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "dev"))
import harness  # noqa: E402
spec = importlib.util.spec_from_file_location("face_module", ROOT / "dev/test-face-module.py")
module = importlib.util.module_from_spec(spec)
spec.loader.exec_module(module)

WINDOWS = os.name == "nt"
RATE = 48000
OFFSET = 80  # ms, as somebody set it in OBS for this microphone: the filter leaves it alone.
# Nothing of this computer: no sound card, no camera, no Bluetooth.
QUIET = """wireplumber.profiles = { main = { hardware.audio = disabled, hardware.bluetooth = disabled, hardware.video-capture = disabled } }
"""
ROOM = """context.objects = [ { factory = adapter args = { factory.name = support.null-audio-sink node.name = room
  media.class = Audio/Sink audio.position = [ FL FR ] monitor.channel-volumes = true } } ]
"""


QUIETLY = ["--disable-missing-files-check", "--disable-shutdown-check", "--disable-updater"]


def linux(args, folder, env, start, until, running, log):
    """A sound server and a display of the test's own. What a program needs to find them."""
    for one in () if args.plugin else ("pipewire", "wireplumber", "pipewire-pulse"):
        start(one)
    if not args.plugin:
        until("a sound server", lambda: "room.monitor" in sp.run(["pactl", "list", "short", "sources"], env=env, capture_output=True, text=True).stdout)
    if args.on == "card":
        start("sway", "-c", str(folder / "sway"), WLR_BACKENDS="headless", WLR_LIBINPUT_NO_DEVICES="1")
        return {"WAYLAND_DISPLAY": until("a compositor", lambda: next((one.name for one in folder.glob("wayland-*") if one.suffix != ".lock"), None))}
    read, write = os.pipe()
    running.append(sp.Popen(["Xvfb", "-displayfd", str(write), "-screen", "0", "1280x720x24", "-nolisten", "tcp"], env=env,
                            pass_fds=[write], stdout=log, stderr=log))
    return {"DISPLAY": ":" + os.read(read, 16).decode().strip(), "LIBGL_ALWAYS_SOFTWARE": "1"}


def settings(config, args, port, films):
    camera, scene, mic, game = (str(uuid.uuid4()) for _ in range(4))
    module.write(config / "global.ini", "[General]\nBrowserHWAccel=false\n")
    module.write(config / "user.ini", "[General]\nFirstRun=true\n[Basic]\nProfile=Untitled\nProfileDir=Untitled\n"
                 "SceneCollection=Untitled\nSceneCollectionFile=Untitled\n")
    module.write(config / "basic/profiles/Untitled/basic.ini", f"""[General]
Name=Untitled
[Output]
Mode=Advanced
[AdvOut]
RecType=Standard
RecFilePath={films.as_posix()}
RecFormat2=mkv
RecEncoder=obs_x264
RecAudioEncoder=ffmpeg_aac
RecTracks=3
[Video]
BaseCX=640
BaseCY=360
OutputCX=640
OutputCY=360
FPSType=0
FPSCommon={args.fps}
[Audio]
SampleRate={RATE}
ChannelSetup=Stereo
""")
    sound = {"volume": 1.0, "enabled": True, "muted": False, "settings": {"device_id": "room.monitor"}}
    lens, hears = ("dshow_input", "wasapi") if WINDOWS else ("v4l2_input", "pulse")
    again = "_v9" if args.plugin else ""  # The test's own: no other plugin has this version, so no device can open.
    module.write(config / "basic/scenes/Untitled.json", {
        "name": "Untitled", "current_scene": "Scene", "current_program_scene": "Scene", "scene_order": [{"name": "Scene"}],
        "AuxAudioDevice1": {"name": "Mic/Aux", "uuid": mic, "id": f"{hears}_input_capture", "versioned_id": f"{hears}_input_capture{again}", "mixers": 1,
                            "sync": OFFSET * 1000000, **sound},
        "DesktopAudioDevice1": {"name": "Desktop Audio", "uuid": game, "id": f"{hears}_output_capture", "versioned_id": f"{hears}_output_capture{again}",
                                "mixers": 2, **sound},
        "sources": [
            {"name": "Webcam", "uuid": camera, "id": lens, "versioned_id": lens + again, "enabled": True,
             "settings": {"device_id": "/dev/video99", "auto_reset": False}},
            {"name": "Scene", "uuid": scene, "id": "scene", "versioned_id": "scene", "enabled": True, "settings": {"id_counter": 1, "items": [
                {"name": "Webcam", "source_uuid": camera, "visible": True, "id": 1, "pos": {"x": 0, "y": 0}, "bounds_type": 2,
                 "bounds": {"x": 640, "y": 360}, "scale": {"x": 1, "y": 1}, "align": 5}]}}],
        "groups": [], "transitions": [], "modules": {}, "version": 2})
    module.write(config / "plugin_config/obs-websocket/config.json", {"server_enabled": True, "server_port": port, "auth_required": False,
                                                                      "first_load": False, "alerts_enabled": False})
    for name in ("streamerz-face", "drawn-camera")[:1 + args.plugin]:
        target = args.obs / "obs-plugins/64bit" if WINDOWS else config / f"plugins/{name}/bin/64bit"
        target.mkdir(parents=True, exist_ok=True)
        shutil.copy(args.build / (name + (".dll" if WINDOWS else ".so")), target)


def beeps(path, at):
    """A steady low tone, where a click shows, and a beep at each whole second. `at` is the time its first sample has."""
    low = [int(3000 * math.sin(2 * math.pi * 200 * i / RATE)) for i in range(RATE)]
    high = [int(16000 * math.cos(2 * math.pi * 1000 * i / RATE)) if i < RATE // 10 else 0 for i in range(RATE)]
    one = array.array("h", (value for pair in zip(low, high) for value in pair)).tobytes()
    with wave.open(str(path), "wb") as file:
        file.setparams((2, 2, RATE, 0, "NONE", ""))
        file.writeframes((one * 150)[4 * round(at % 1 * RATE):])


def track(film, number):
    raw = sp.run(["ffmpeg", "-v", "error", "-i", film, "-map", f"0:a:{number}", "-f", "f32le", "-ac", "2", "-"], capture_output=True, check=True).stdout
    sound = array.array("f", raw)
    left, right, at = sound[::2], sound[1::2], []
    i, end = 0, len(right)
    while i < end:
        if right[i] > .2 or right[i] < -.2:
            at.append(i / RATE)
            i += RATE // 2
        else:
            i += 1
    # A pure tone bends by its own square: what is left over is a click.
    bend = 2 - 2 * math.cos(2 * math.pi * 200 / RATE)
    rough = array.array("f", (abs(left[i + 1] - (2 - bend) * left[i] + left[i - 1]) for i in range(1, len(left) - 1)))
    return at, rough


def flashes(film):
    raw = sp.run(["ffmpeg", "-v", "error", "-i", film, "-map", "0:v", "-vf", "crop=60:30:4:4,scale=1:1,format=gray", "-fps_mode", "passthrough",
                  "-f", "rawvideo", "-"], capture_output=True, check=True).stdout
    times = sp.run(["ffprobe", "-v", "error", "-select_streams", "v", "-show_entries", "packet=pts_time", "-of", "csv=p=0", film],
                   capture_output=True, text=True, check=True).stdout.replace(",", " ").split()
    times = sorted(map(float, times))
    assert abs(len(raw) - len(times)) < 2, (len(raw), len(times))
    return [times[i] for i in range(1, min(len(raw), len(times))) if raw[i] > 128 >= raw[i - 1]]


def near(times, at):
    best = min(times, key=lambda one: abs(one - at))
    return best if abs(best - at) < .45 else None


def measure(film):
    """What the finished recording holds: every flash, and when its beep is heard on both tracks."""
    how = json.loads(film.with_suffix(".parts.json").read_text())
    on, fps, camera, parts = (how[key] for key in ("on", "fps", "camera", "parts"))
    (voice, rough), (game, _), lit = track(film, 0), track(film, 1), flashes(film)
    # Each recorded track starts on a block of its own, 21 ms long, so all is told from the part without a filter.
    each = [(at, near(voice, at), near(game, at)) for at in lit]
    each = [(at, (heard - game) * 1000, (heard - at) * 1000) for at, heard, game in each if heard and game]
    first = [row for row in each if parts[0][1] < row[0] < parts[0][2]]
    zero, lips = (statistics.median(row[i] for row in first) for i in (1, 2))
    told, failed, step = {}, [], 1000 / fps + 1
    usual = step if how.get("busy") else 2  # With nothing left of the processor many pictures come one step late.
    print(f"     tracking on the {on}, OBS {fps} and camera {camera} pictures a second")
    print(f"     {'':30}{'camera held back':>18}{'voice waited':>16}{'voice from the lips':>22}")
    for what, begins, ends, said in parts:
        rows = [(waited - zero, off - lips) for at, waited, off in each if begins + .3 < at < ends - .3]
        waited, off = ([row[i] for row in rows] for i in (0, 1))
        told[what] = {"heldBackMs": said, "voiceWaitedMs": statistics.median(waited), "beeps": len(rows),
                      "fromTheLipsMs": statistics.median(off), "nearestMs": min(off), "farthestMs": max(off)}
        print(f"     {what:30}{'/'.join(map(str, said)) + ' ms':>18}{statistics.median(waited):>13.2f} ms"
              f"{statistics.median(off):>+11.2f} ms ({min(off):+.1f} to {max(off):+.1f})")
        if len(rows) < ends - begins - 2.5 or abs(told[what]["fromTheLipsMs"]) > usual or max(map(abs, off)) > step:
            failed.append(f"{what}: the voice left the lips")
        # OBS short of time can move the other track, which no filter touches, by a block. The lips still tell.
        if len(said) == 1 and not how.get("busy") and abs(told[what]["voiceWaitedMs"] - round(said[0] * fps / 1000) * 1000 / fps) > .5:
            failed.append(f"{what}: the voice did not wait as long as the picture")
    click = max(rough[round(parts[0][1] * RATE):round(parts[-1][2] * RATE)])
    print(f"     the sharpest corner in the sound: {click:.4f}")
    beeps = [(at, waited - zero, off - lips) for at, waited, off in each]
    film.with_suffix(".json").write_text(json.dumps({"parts": told, "click": click, "beeps": beeps}, indent=1))
    assert not failed, failed
    print(f"ok   the voice stays with the lips. The recording: {film}")


def shake(face, seed, seconds=50):
    chance, end, changes, slowest = random.Random(seed), time.monotonic() + seconds, 0, 0
    while (began := time.monotonic()) < end:
        what = chance.random()
        if what < .15:
            face("off")
        elif what < .5:
            face("status")
        else:
            face("set", look=chance.choice(["cat", "lynx", "brass"]), camera="Webcam", quality=chance.choice(["glued", "automatic", "fastest"]),
                 maxDelayMs=chance.choice([40, 70]))
        changes, slowest = changes + (what < .15 or what >= .5), max(slowest, time.monotonic() - began)
        time.sleep(chance.choice([0, 0, .02, .2, .6]))
    return changes, slowest


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("build", type=Path, nargs="?")
    parser.add_argument("binary", nargs="?", type=Path, default=ROOT / "target/fast/Streamerz")
    parser.add_argument("--out", type=Path, default=ROOT / "target/face-sync")
    parser.add_argument("--on", choices=["card", "processor"], default="card")
    parser.add_argument("--fps", type=int, default=30, help="Pictures a second of OBS")
    parser.add_argument("--camera", type=int, default=30, help="Pictures a second of the webcam")
    parser.add_argument("--busy", type=int, default=0, help="Processes that only burn the processor beside it, so that tracking is late")
    parser.add_argument("--plugin", action="store_true", default=WINDOWS, help="The camera and the sounds of the test's plugin")
    parser.add_argument("--obs", type=Path, help="On Windows: a copy of OBS that the test may write in")
    parser.add_argument("--without", action="store_true", help="Never put a look on: what OBS does by itself")
    parser.add_argument("--shake", type=int, metavar="SEED", help="Measure nothing: change the filter hundreds of times in 50 seconds, "
                        "at any moment, to see that OBS survives it")
    parser.add_argument("--measure", type=Path, metavar="FILM", help="Only measure a recording, made here or on another computer")
    args = parser.parse_args()
    if args.measure:
        return measure(args.measure.resolve())
    if not args.build or (WINDOWS and not args.obs):
        parser.error("give the folder with the add-on" + (", and --obs" if WINDOWS else ""))
    args.build, args.binary, out = args.build.resolve(), args.binary.resolve(), args.out.resolve()
    out.mkdir(parents=True, exist_ok=True)
    port, obs_port, name = harness.free_port(), harness.free_port(), "Streamerz sync test " + uuid.uuid4().hex
    running = []
    with tempfile.TemporaryDirectory(prefix="streamerz-sync-", ignore_cleanup_errors=WINDOWS) as scratch:
        folder = Path(scratch)
        os.chmod(folder, 0o700)
        films = folder / "films"
        films.mkdir()
        if WINDOWS:
            mine = args.obs / "config/of-the-sync-test"
            assert mine.exists() or not (args.obs / "config").exists(), f"{args.obs} has somebody's settings: give a copy without its config folder"
            shutil.rmtree(args.obs / "config", ignore_errors=True)
            module.write(mine, "")
        settings(args.obs / "config/obs-studio" if WINDOWS else folder / "obs-studio", args, obs_port, films)
        module.write(folder / "wireplumber/wireplumber.conf.d/quiet.conf", QUIET)
        module.write(folder / "pipewire/pipewire.conf.d/room.conf", ROOM)
        module.write(folder / "sway", "output HEADLESS-1 resolution 1280x720\n")
        module.write(folder / "app/fixture.json", {
            "setup_completed": True, "start_hidden": True, "updates": "ignore", "instance_name": name, "websockets": {"port": port},
            "obs": {"connections": [{"id": module.CONNECTION, "name": "Test", "host": "127.0.0.1", "port": obs_port, "password": "", "version": 5,
                                     "autoConnect": True, "reconnect": True, "retryInterval": 1}]}})
        env = {key: value for key, value in os.environ.items() if key not in (
            "WAYLAND_DISPLAY", "DISPLAY", "SWAYSOCK", "HYPRLAND_INSTANCE_SIGNATURE", "PULSE_SERVER", "PIPEWIRE_REMOTE", "PIPEWIRE_RUNTIME_DIR",
            "OBS_PLUGINS_PATH", "OBS_PLUGINS_DATA_PATH")}
        env.update(HOME=scratch, XDG_CONFIG_HOME=scratch, XDG_CACHE_HOME=f"{scratch}/cache", XDG_DATA_HOME=f"{scratch}/data", XDG_STATE_HOME=f"{scratch}/state",
                   XDG_RUNTIME_DIR=scratch, DBUS_SESSION_BUS_ADDRESS="disabled:", DBUS_SYSTEM_BUS_ADDRESS="disabled:")
        if WINDOWS:
            env.update(APPDATA=scratch, LOCALAPPDATA=scratch, TEMP=scratch, TMP=scratch)
        log = (folder / "all.log").open("a")

        def start(*command, cwd=None, **more):
            running.append(sp.Popen(command, env={**env, **more}, cwd=cwd, stdout=log, stderr=log))
            return running[-1]

        def until(what, check, seconds=20):
            end = time.monotonic() + seconds
            while not (found := check()):
                assert time.monotonic() < end, what
                time.sleep(.1)
            return found

        try:
            if WINDOWS:
                # The plugins somebody added to the OBS of this computer stay out.
                binary, more, desk = args.obs / "bin/64bit/obs64.exe", {"ProgramData": scratch, "STREAMERZ_TEST_SPEAKS": str(args.camera)}, {}
                start(str(binary), "--portable", "--multi", "--minimize-to-tray", *QUIETLY, cwd=binary.parent, **more)
            else:
                desk = linux(args, folder, env, start, until, running, log)
                more = {"STREAMERZ_TEST_SPEAKS": str(args.camera)} if args.plugin else {
                    "LD_PRELOAD": str(args.build / "webcam.so"), "STREAMERZ_TEST_FPS": str(args.camera)}
                start("obs", "--multi", *QUIETLY, **desk, **more, QT_QPA_PLATFORM="wayland" if "WAYLAND_DISPLAY" in desk else "xcb")
            obs = module.Obs.__new__(module.Obs)

            def connect():
                assert running[-1].poll() is None, "OBS ended"
                try:
                    return module.client(obs_port)
                except OSError:
                    return None
            obs.ws = until("OBS", connect, 40)
            obs.ws.ask({"op": 1, "d": {"rpcVersion": 1, "eventSubscriptions": 0}})
            binary = shutil.copy2(args.binary, folder / ("Streamerz.exe" if WINDOWS else "Streamerz"))
            start(str(binary), "--hidden", "--config", str(folder / "app/fixture.json"), STREAMERZ_DEV="1", STREAMERZ_DEV_PORT=str(port),
                  **{key: value for key, value in desk.items() if key != "LIBGL_ALWAYS_SOFTWARE"})

            def app():
                try:
                    return module.client(port, name)
                except OSError:
                    return None
            ws = until("Streamerz", app)

            def face(op, **said):
                if args.without and op != "status":
                    return {}
                answer = ws.ask({"request": "StreamerzObsFace", "id": "t", "op": op, **said})
                assert answer["status"] == "ok", answer
                return answer

            def stop():
                film = obs.request("StopRecord")["outputPath"]
                until("the recording", lambda: not obs.request("GetRecordStatus")["outputActive"])
                return film

            ws.ask({"request": "StreamerzConnection", "id": "t", "kind": "obs_connection", "itemId": module.CONNECTION, "action": "connect"})
            until("the add-on", lambda: ws.ask({"request": "StreamerzObsFace", "id": "t", "op": "list"}).get("addon") == "ready", 30)
            if not args.plugin:
                # On the clock of the webcam, but for what the sound server takes to start: some milliseconds.
                soon = time.monotonic() + .5
                beeps(folder / "beeps.wav", soon + .05)
                time.sleep(max(0, soon - time.monotonic()))
                start("pw-play", "--target", "room", str(folder / "beeps.wav"))
            time.sleep(3)
            for _ in range(args.busy):
                start(sys.executable, "-c", "while True: pass")
            obs.request("StartRecord")
            if args.shake is not None:
                changes, slowest = shake(face, args.shake)
                stop()
                print(f"ok   {changes} changes, each answered within {slowest * 1000:.0f} ms")
                return
            parts = []

            def part(what, seconds):
                time.sleep(1)  # What changes, changes in this second.
                begins, end = obs.request("GetRecordStatus")["outputDuration"] / 1000, time.monotonic() + seconds
                said = set()
                while time.monotonic() < end:
                    said.add(face("status").get("cameraDelayMs") or 0)
                    time.sleep(.25)
                parts.append((what, begins, obs.request("GetRecordStatus")["outputDuration"] / 1000, sorted(said)))

            part("No filter", 8)
            face("set", look="cat", camera="Webcam", quality="automatic", maxDelayMs=70)
            time.sleep(4)  # The models wake up.
            part("Automatic", 12)
            assert args.without or face("status")["microphoneState"] == "on", face("status")
            face("set", look="cat", camera="Webcam", quality="glued")
            time.sleep(2)
            part("Always exact", 12)
            face("off")
            part("Taken off", 6)
            for _ in range(3):
                face("set", look="cat", camera="Webcam", quality="glued")
                time.sleep(2.5)
                face("off")
                time.sleep(1.5)
            part("After three times on and off", 5)
            film = out / f"{args.on}-{args.fps}-{args.camera}.mkv"
            shutil.move(stop(), film)
            kept = obs.request("GetInputAudioSyncOffset", inputName="Mic/Aux")["inputAudioSyncOffset"]
            assert kept == OFFSET, f"OBS's own offset of the microphone was changed: {kept}"
            until("the filter gone from the microphone", lambda: not obs.request("GetSourceFilterList", sourceName="Mic/Aux")["filters"])

            how = {"on": args.on, "fps": args.fps, "camera": args.camera, "busy": args.busy, "parts": parts}
            film.with_suffix(".parts.json").write_text(json.dumps(how))
            if shutil.which("ffmpeg"):
                measure(film)
            else:
                print(f"     recorded, but not measured without ffmpeg: python3 -P dev/face-sync.py --measure {film}")
        except BaseException:
            print("ended already:", [str(one.args[0]) for one in running if one.poll() is not None])
            shutil.copy(folder / "all.log", out / "log.txt")
            for one in (args.obs / "config/obs-studio" if WINDOWS else folder / "obs-studio").glob("*/*.txt"):  # logs and crashes
                shutil.copy(one, out / f"obs-{one.parent.name}.txt")
            raise
        finally:
            # In this order: OBS falls over when its display goes first.
            crashed = []
            for one in reversed(running):
                if one.poll() is None:
                    one.terminate()
                try:
                    one.wait(10)
                except sp.TimeoutExpired:
                    one.kill()
                if one.returncode in (-signal.SIGSEGV, -signal.SIGABRT, 0xC0000005):
                    crashed.append(one.args[0])
            if crashed:
                print("CRASHED:", *crashed, flush=True)
                shutil.copy(folder / "all.log", out / "log.txt")
        assert not crashed, crashed


if __name__ == "__main__":
    main()

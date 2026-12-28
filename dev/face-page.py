#!/usr/bin/env python3
"""The Face filters page beside a stand-in OBS (dev/fake_obs.py): the gallery, putting looks on and off, their options,
what the page says when OBS closes and comes back. No camera, no real OBS, and nothing of the person's settings.

    DISPLAY=:99 python3 -P dev/face-page.py [target/fast/Streamerz] [--out FOLDER] [--locale pt_BR] [--theme light] [--camera]

With --camera it only looks at the settings of the camera, and with --no-install the add-on is there from the start. Both
also work while an OBS is open on this computer, which the installation rightly refuses.

It needs a hidden display and a build with `cargo build --profile fast --features dev-ui`. On Windows it runs as it is
(`python -X utf8 dev/face-page.py Streamerz.exe`), through the window's own input, and leaves the installation out: the
add-on would go in the folder all of the computer's OBS share.
"""
import sys
sys.path.append(sys.path.pop(0))  # dev/locale.py would hide the standard module
import argparse
import json
import os
import shutil
import subprocess
import tempfile
import time
import uuid
from pathlib import Path

WINDOWS = os.name == "nt"
ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "dev"))
import harness  # noqa: E402
if not WINDOWS:
    from journeys.face import BUILD  # noqa: E402

CONNECTION = "c0000000-0000-4000-8000-000000000001"


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("binary", nargs="?", type=Path, default=ROOT / "target/fast/Streamerz")
    parser.add_argument("--out", type=Path, default=ROOT / "target/face-page")
    parser.add_argument("--locale", default="en_US")
    parser.add_argument("--theme", choices=("dark", "light"), default="dark")
    parser.add_argument("--camera", action="store_true")
    parser.add_argument("--no-install", action="store_true", default=WINDOWS)
    args = parser.parse_args()
    out = args.out.resolve()
    out.mkdir(parents=True, exist_ok=True)
    text = json.loads((ROOT / f"assets/locales/{args.locale}.json").read_text(encoding="utf-8"))
    port, obs_port = harness.free_port(), harness.free_port()
    harness.PORT = port
    name = "Streamerz face test " + uuid.uuid4().hex
    with tempfile.TemporaryDirectory(prefix="streamerz-face-", ignore_cleanup_errors=WINDOWS) as folder:
        config = Path(folder) / "streamerz"
        config.mkdir()
        (config / "fixture.json").write_text(json.dumps({
            "setup_completed": True, "start_hidden": False, "locale": args.locale, "theme": args.theme, "desktop_colors": False,
            "updates": "ignore", "instance_name": name, "websockets": {"port": port},
            "obs": {"connections": [{"id": CONNECTION, "name": "Test", "host": "127.0.0.1", "port": obs_port,
                                     "password": "", "version": 5, "autoConnect": True, "reconnect": True, "retryInterval": 1}]}}))
        # An OBS folder of its own, so the add-on can be put somewhere.
        (Path(folder) / "obs-studio/basic").mkdir(parents=True)
        (Path(folder) / "obs-studio/global.ini").write_text(f"[General]\nLastVersion={32 << 24}\n")
        binary = Path(shutil.copy2(args.binary, Path(folder) / ("Streamerz.exe" if WINDOWS else "Streamerz")))
        env = dict(os.environ, DISPLAY=os.environ.get("DISPLAY", ":99"), HOME=folder, XDG_CONFIG_HOME=folder, XDG_CACHE_HOME=f"{folder}/cache",
                   XDG_DATA_HOME=f"{folder}/data", STREAMERZ_DEV="1", STREAMERZ_DEV_PORT=str(port))
        env.pop("WAYLAND_DISPLAY", None)
        if WINDOWS:
            env.update(APPDATA=folder, LOCALAPPDATA=folder, TEMP=folder, TMP=folder)
        # Putting it in place is what is looked at here, not building it: that needs the add-on's repository beside this one.
        if not WINDOWS:
            addon = Path(folder) / "streamerz-obs"
            (addon / "scripts").mkdir(parents=True)
            (addon / "CMakeLists.txt").touch()
            (addon / "scripts/build-face.py").write_text(BUILD)
        env["STREAMERZ_ADDONS"] = folder

        def obs(plugins="all"):
            return subprocess.Popen([sys.executable, "-P", str(ROOT / "dev/fake_obs.py"), "--port", str(obs_port), "--plugins", plugins,
                                     "--scene", str(config / "scene.json")],
                                    stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)

        fake = obs("all" if args.camera or args.no_install else "source-clone")
        with (out / "runtime.log").open("w") as log:
            app = subprocess.Popen([str(binary), "--config", str(config / "fixture.json")], env=env, stdout=log, stderr=log)
        try:
            def until(what, check, seconds=15):
                deadline = time.monotonic() + seconds
                while not (found := check()):
                    if time.monotonic() > deadline or app.poll() is not None:
                        ui(f"shot {out / 'failure.png'}")
                        raise SystemExit(f"FAILED: {what}")
                    time.sleep(.05)
                return found

            ws = None
            for _ in range(300):
                try:
                    ws = harness.Ws(expected_name=name)
                    break
                except OSError:
                    time.sleep(.1)
            assert ws, "no Streamerz"

            def ui(command):
                return ws.ask({"request": "StreamerzUi", "id": "ui", "do": command}).get("result", "")

            def face(**ask):
                return ws.ask({"request": "StreamerzObsFace", "id": "face", **ask})

            def shown(label):
                return [e for e in json.loads(ui("bounds " + label) or "[]") if e["label"] == label and e.get("enabled", True)]

            def click(label, role=None, button=1, last=False):
                def found():
                    entries = [e for e in shown(label) if role is None or role in e["role"]]
                    return entries[-1 if last else 0] if entries else None
                until(f"{label} is there", found)
                time.sleep(.25)
                e = found()
                assert ui(f"click {round(e['x'] + e['w'] / 2)} {round(e['y'] + e['h'] / 2)} {button} 1") == "ok"

            def shot(stem):
                time.sleep(.4)
                assert ui(f"shot {out / (stem + '.png')}").startswith("saved "), stem

            def on():
                said = face(op="status", camera="Camera")
                return [layer["key"] for layer in said.get("result", said).get("layers", [])]

            def resting():
                before = ui("frames")
                time.sleep(1)
                return ui("frames") == before

            until("the window", lambda: ui("pageready") == "true", 30)
            # A dev run connects to nothing by itself.
            ws.ask({"request": "StreamerzConnection", "id": "s", "kind": "obs_connection", "itemId": CONNECTION, "action": "connect"})
            assert ui("page Faces") == "ok"

            def camera():
                """A camera that is slow and behind: what the page says, what helps, and what is under Advanced."""
                until("the gallery", lambda: shown(text["face.make"]), 40)

                def down():
                    e = shown(text["face.make"])[0]
                    return ui(f"wheel {round(e['x'])} {round(e['y']) + 450} 9000") == "ok"
                for width, height in ((540, 700), (1100, 800)):
                    assert ui(f"resize {width} {height}") == "ok"
                    until("the last row", lambda: down() and shown(text["face.speed.check"]))
                    cut = ui("overflow")
                    assert cut in ("", "[]", "none"), cut
                    shot(f"camera-{width}")
                click(text["face.speed.check"], "Button")
                until("both are offered", lambda: shown(text["face.speed.catch"]) and shown(text["face.speed.keep"]))
                for width, height in ((540, 700), (1100, 800)):
                    assert ui(f"resize {width} {height}") == "ok"
                    until("the buttons", lambda: down() and shown(text["face.speed.catch"]))
                    cut = ui("overflow")
                    assert cut in ("", "[]", "none"), cut
                    shot(f"camera-slow-{width}")
                click(text["face.speed.keep"], "Button")
                until("it asks first", lambda: shown(text["dialogs.cancel"]))
                shot("camera-asks")
                click(text["dialogs.cancel"], "Button", last=True)
                until("nothing changed", lambda: not shown(text["dialogs.cancel"]))
                click(text["face.adjust"], "Button", last=True)
                until("its settings", lambda: shown(text["face.apply"]))
                shot("camera-advanced")
                click(text["face.fix"])
                click(text["face.apply"], "Button")
                until("it asks before it does that by itself", lambda: shown(text["face.fix.yes"]))
                shot("camera-fix-asks")
                click(text["face.fix.yes"], "Button")
                until("the camera is as it should be", lambda: not shown(text["face.fix.yes"])
                      and not shown(text["face.speed.keep"]) and shown(text["face.speed.check"]))
                shot("camera-kept")

            def install():
                nonlocal fake
                # Put the add-on in place the way a person does, and see that it is really there.
                click(text["addons.install"], "Button")
                until("it asks first", lambda: shown(text["dialogs.cancel"]))
                shot("install-asks")
                # The page has an Install of its own under the question: this one is beside Cancel.
                answer = until("Install is beside Cancel", lambda: next(
                    (e for c in shown(text["dialogs.cancel"]) for e in shown(text["addons.install"]) if abs(e["y"] - c["y"]) < 4), None))
                assert ui(f"click {round(answer['x'] + answer['w'] / 2)} {round(answer['y'] + answer['h'] / 2)} 1 1") == "ok"
                module = Path(folder) / "obs-studio/plugins/streamerz-face/bin/64bit/streamerz-face.so"
                until("the add-on is in the OBS folder", module.is_file, 30)
                until("it says so", lambda: shown(text["dialogs.ok"]))
                shot("installed")
                click(text["dialogs.ok"], "Button", last=True)
                shot("restart-obs")
                fake.terminate()
                fake.wait(10)
                fake = obs()
                until("OBS came back with the add-on", lambda: shown(text["face.make"]), 40)

            if args.camera:
                camera()
                print(f"ok: pictures in {out}")
                return
            if not args.no_install:
                install()
            until("the gallery", lambda: shown(text["face.make"]), 40)
            shot("ready")
            for width, height in ((1100, 800), (540, 700)):
                assert ui(f"resize {width} {height}") == "ok"
                time.sleep(.4)
                cut = ui("overflow")
                assert cut in ("", "[]", "none"), cut
                shot(f"page-{width}")
            ui("resize 1100 800")
            time.sleep(.4)
            def use(look):
                click(text[f"face.look.{look}"], "Button", button=3)
                click(text["face.try.use"])

            # The pretend OBS has no picture to give: a press tries the look, says so, and changes nothing on stream.
            click(text["face.look.cat"], "Button")
            time.sleep(1)
            assert on() == [], "a trial went on stream"
            shot("no-picture")
            use("cat")
            until("the cat is on", lambda: on() == ["cat"])
            use("dog")
            until("a dog takes the cat's place", lambda: on() == ["dog"])
            until("it is listed", lambda: shown(text["face.adjust"]))
            shot("on")
            click(text["face.adjust"], "Button")
            until("its options", lambda: shown(text["face.apply"]))
            shot("options")
            click(text["dialogs.cancel"], "Button", last=True)
            until("they close", lambda: not shown(text["face.apply"]))
            click(text["face.look.dog"], "Button", button=3)
            until("its menu", lambda: len(shown(text["face.take"])) == 1)
            shot("menu")
            ui("key escape")
            click(text["face.make"], "Button")
            until("what a look can start from", lambda: shown(text["face.make.obs"]))
            for width, height in ((540, 700), (1100, 800)):
                assert ui(f"resize {width} {height}") == "ok"
                time.sleep(.4)
                cut = ui("overflow")
                assert cut in ("", "[]", "none"), cut
                shot("make" if width == 1100 else "make-540")
            # The editor of a copy, wide and narrow, then back without having changed anything.
            click(text["face.look.dog"], "Button")
            until("the editor", lambda: shown(text["face.make.add"]))
            for width, height in ((540, 700), (1100, 800)):
                assert ui(f"resize {width} {height}") == "ok"
                time.sleep(.4)
                cut = ui("overflow")
                assert cut in ("", "[]", "none"), cut
                shot(f"editor-{width}")
            click(text["face.title"], "Button")
            until("the gallery", lambda: shown(text["face.make"]))
            click(text["face.make"], "Button")
            until("what a look can start from again", lambda: shown(text["face.make.obs"]))
            click(text["face.make.obs"], "Button")
            until("a picture's options", lambda: shown(text["face.apply"]))
            shot("picture")
            click(text["dialogs.cancel"], "Button", last=True)
            until("they close", lambda: not shown(text["face.apply"]))
            camera()
            # A page nobody touches draws nothing (a field's caret may blink for 5 seconds first).
            until("the page rests", resting, 20)
            # OBS closes with a look on. It keeps it in its scene collection, and comes back with it.
            fake.terminate()
            fake.wait(10)
            until("the page says OBS is gone", lambda: not shown(text["face.try.start"]), 20)
            shot("gone")
            fake = obs()
            until("the look is still on", lambda: on() == ["dog"], 40)

            def top():
                make = shown(text["face.make"])
                return make and ui(f"wheel {round(make[0]['x'])} {round(make[0]['y']) + 450} -9000") == "ok"
            until("the page shows it", lambda: top() and shown(text["face.take"]))
            click(text["face.take"], "Button")
            until("it comes off", lambda: on() == [])
            print(f"ok: pictures in {out}")
        finally:
            for process in (app, fake):
                process.terminate()
            for process in (app, fake):
                try:
                    process.wait(10)
                except subprocess.TimeoutExpired:
                    process.kill()


if __name__ == "__main__":
    main()

"""Start without a plugin. Only the compiler output and OBS are stand-ins."""
import fcntl
import json
import shutil
import subprocess as sp

from floating import stop
from .studio import install_obs, open_obs

BUILD = """
from pathlib import Path
import time
time.sleep(.8)
out = Path("build")
out.mkdir()
for name, value in {"minimum-obs":"32.0.0", "build-id":"test", "version":"1.0.0",
                    "streamerz-face.so":"private fake OBS module"}.items():
    (out/name).write_text(value)
"""
FAILURE = "Face test compiler could not write the module"


def status(w):
    view = w.ask("StreamerzCoreView", domain="faces")
    return json.dumps(view["sections"])


def error(w, instruction, detail=None):
    # The message in a notice is plain painted text, not a button in 'bounds'.
    image = w.folder / w.step["images"][-1]
    text = sp.check_output(["tesseract", image, "stdout", "--psm", "11"], text=True,
                           stderr=sp.DEVNULL, timeout=8)
    (w.folder / "notice.txt").write_text(text)
    if instruction.lower() not in " ".join(text.lower().split()):
        w.fail(f"The notice needs a next step ({instruction})")
    if "log page" in text.lower() or detail:
        lines = w.ask("StreamerzCoreView", domain="log")["log"]["lines"]
        if not detail or not any(detail in line["text"] for line in lines):
            w.fail("The notice points to a Log page with no explanation")


def face(w):
    case = w.result["name"]
    repo = w.home / "streamerz-obs"
    (repo / "scripts").mkdir(parents=True)
    (repo / "CMakeLists.txt").touch()
    script = f"import time\ntime.sleep(.8)\nraise SystemExit({FAILURE!r})" if case == "face-failure" else BUILD
    (repo / "scripts/build-face.py").write_text(script)
    module = w.home / "obs-studio/plugins/streamerz-face/bin/64bit/streamerz-face.so"
    if case != "face-absent":
        install_obs(w)
    w.start(setup=True)
    w.observe("Start with no add-on and no connections", "Face filters is in the sidebar.", "Face filters")
    w.click("Face filters", "The page explains privacy, the add-on and how to set up OBS.", "Install")
    # Linux checks /proc for OBS. A pretend open OBS must not block other installers.
    with (w.folder.parent / "installer.lock").open("w") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        if case == "face-open":
            exe = w.home / "obs"
            shutil.copyfile("/usr/bin/sleep", exe)
            exe.chmod(0o700)
            marker = sp.Popen([exe, "30"], env=w.env)
            w.stack.callback(stop, marker)
            w.click("Install", "Close OBS first, with a button to check again.", "Check again")
            stop(marker)
            w.click("Check again", "The confirmation now shows where the add-on will go.", "Cancel",
                    action="Close OBS and click Check again")
        elif case == "face-absent":
            w.click("Install", "The notice says to open OBS once, then check again.", "OK")
            error(w, "Open OBS once")
            w.click("OK", "Install is available again.", lambda: not w.has("OK"))
            return
        else:
            w.click("Install", "See the destination. The page must not say Installing yet.", "Cancel")
        if '"Installing"' in status(w):
            w.fail("Installing before consent")
        if case == "face-cancel":
            w.click("Cancel", "No install starts. Install stays available.", lambda: not w.has("Cancel"))
            if module.exists() or (repo / "build").exists():
                w.fail("Cancelled but built or installed the plugin")
            return
        if case == "face-failure":
            w.expected.append(r"\[WARN\] Add-ons: python3 -P scripts/build-face\.py failed")
        w.click("Install", "Only now does the page say Installing.", lambda: not w.has("Cancel"),
                index=-1, role="Button", action="Confirm Install")
        if '"Installing"' not in status(w) and not w.has("OK"):
            w.fail("No busy state after approval")
        if case == "face-failure":
            w.observe("Wait for a broken build", "A notice directs you to a Log entry explaining the failure.", "OK")
            error(w, "Log page", FAILURE)
            w.click("OK", "Return to an Install button that can retry.", lambda: not w.has("OK") and w.has("Install"))
            return
        w.observe("Wait for the build", "The notice says the add-on is in place. Start OBS to use it.", "OK")
        if not module.exists():
            error(w, "Log page", FAILURE)
            raise RuntimeError("Install completed without a module in the OBS folder")
        w.click("OK", "The page says to start or restart OBS.", lambda: not w.has("OK"))
    if case == "face-open":
        return
    open_obs(w)
    w.click("Set up OBS", "Stream Apps offers to connect to this OBS.", "OBS Studio",
            action="Start OBS and click Set up OBS")
    w.click("Connect OBS", "OBS Studio is connected.", lambda: "connected and identified" in w.log.read_text())
    w.click("Face filters", "The gallery is ready, with a camera and no active look.", "Make your own")

    def layers():
        reply = w.ask("StreamerzObsFace", op="status", camera="Camera")
        return [layer["key"] for layer in reply.get("result", reply).get("layers", [])]

    # The pretend OBS has no camera picture. dev/test-face-module.py tries looks on in a real one.
    w.click("Cat", "Without a picture it says what to check. Viewers still see no look.", "Turn on preview", role="Button")
    if layers():
        w.fail("A private trial went on stream")
    for look in ("Cat", "Dog"):
        w.click(look, "Its menu offers to try it or to use it on stream.", "Use on stream", role="Button", button=3,
                action=f"Right-click {look}")
        w.click("Use on stream", f"Only {look} is on. Adjust and Take off are available.",
                lambda: w.has("Adjust") and layers() == [look.lower()])
    w.expected.append(r"\[WARN\] OBS 'OBS Studio': connection closed")
    stop(w.fake)
    w.observe("Close OBS", "The page says OBS comes back by itself, and offers no setup.",
              lambda: not w.has("Adjust") and not w.has("Set up OBS"))
    open_obs(w)
    w.observe("Start OBS again", "Dog returns on its own.", lambda: w.has("Adjust") and layers() == ["dog"], 25)
    w.click("Take off", "No look remains on the camera.", lambda: not w.has("Adjust") and not layers())


def timing(w):
    from .studio import first
    first(w)
    w.click("Face filters", "The gallery is ready.", "Make your own")
    w.click("Cat", "Its menu offers to use it on stream.", "Use on stream", role="Button", button=3, action="Right-click Cat")
    w.click("Use on stream", "Cat is on.", "Adjust")

    def scroll(times):
        w.desk.hand("to", *w.at("Look again") if w.has("Look again") else w.at("Adjust"))
        w.desk.run("xdotool", "click", "--repeat", str(times), "--delay", "6", "5")

    w.begin("Scroll down to Camera", "How it follows you is Automatic, and nothing is delayed. The camera has one Check.")
    scroll(160)
    w.check("Check")
    w.click("Check", "The camera is slow because the room is dark, and 0.4 s behind. Each has its own button.", "Catch up")
    w.click("Catch up", "It says how far behind it was. Only the dark room is left.", lambda: w.has("Keep full speed") and not w.has("Catch up"))
    w.click("Keep full speed", "A question says what changes and what it costs.", "Cancel")
    w.click("Cancel", "Nothing changed.", lambda: not w.has("Cancel"))
    w.click("Keep full speed", "The question again.", "Cancel")
    w.click("Keep full speed", "30 pictures a second, as it should be.", lambda: w.has("Check") and not w.has("Cancel") and not w.has("Keep full speed"),
            role="Button", action="Confirm Keep full speed")
    w.click("Adjust", "Advanced: four settings, each with its usual value and a word on what it does.", "Apply", index=-1)
    w.click("Cancel", "Back on the page.", lambda: not w.has("Cancel"))
    w.begin("Narrow the window", "The rows of the camera are readable at a narrow width.")
    window = w.desk.run("xdotool", "search", "--onlyvisible", "--name", "^Streamerz").splitlines()[-1]
    w.desk.run("xdotool", "windowsize", window.decode(), "850", "800")
    scroll(60)
    w.check("Check")

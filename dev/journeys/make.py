"""I have a .glb, put it on my head. With a real private OBS and the real add-on, on a camera that shows a drawn head.

STREAMERZ_FACE_BUILD is a build of streamerz-obs with STREAMERZ_FACE and STREAMERZ_OBS_TEST (see dev/test-face-module.py).
STREAMERZ_GLB may name another model to put on."""
import importlib.util
import io
import json
import os
from pathlib import Path
import re
import signal
import subprocess as sp
import sys
import time

from PIL import Image

from floating import stop, wait
from . import model

DEV = Path(__file__).resolve().parents[1]
BUILD = os.environ.get("STREAMERZ_FACE_BUILD")


def ready(name):
    if name.startswith("make") and not BUILD:
        print(f"{name}: left out, STREAMERZ_FACE_BUILD names no build of the add-on")
        return False
    return True


def private_obs(w, again=False):
    spec = importlib.util.spec_from_file_location("face_module", DEV / "test-face-module.py")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    if not again:
        module.obs_settings(w.home / "obs-studio", Path(BUILD).resolve(), w.obs_port)
    before, os.environ["DISPLAY"] = os.environ.get("DISPLAY"), w.env["DISPLAY"]
    try:
        obs = module.Obs(w.home, w.obs_port)
    finally:
        os.environ.pop("DISPLAY") if before is None else os.environ.update(DISPLAY=before)
    w.stack.callback(stop, obs.process)
    # Its window would lie over ours.
    # xdotool fails while there is none.
    search = ["xdotool", "search", "--onlyvisible", "--name", "^OBS "]
    window = wait(lambda: sp.run(search, env=w.env, capture_output=True, text=True).stdout.split(), 20)[-1]
    w.desk.run("xdotool", "windowmove", window, "1270", "890")
    return module, obs


def files(w, path):
    """A bus of our own, whose Open dialog gives this file back."""
    bus = sp.Popen(["dbus-daemon", "--session", "--nofork", "--print-address=1"], stdout=sp.PIPE, text=True)
    w.stack.callback(stop, bus)
    w.env["DBUS_SESSION_BUS_ADDRESS"] = bus.stdout.readline().strip()
    portal = sp.Popen([sys.executable, "-P", DEV / "fake-portal.py"], env=w.env, stdin=sp.PIPE, stdout=sp.PIPE, text=True)
    w.stack.callback(stop, portal)

    def pick(path):
        portal.stdin.write(f"file {path}\n")
        portal.stdin.flush()
        while portal.stdout.readline().strip() != "file":
            pass
    assert portal.stdout.readline().strip() == "ready"
    pick(path)
    return pick


def share(w, pick, mine, on):
    file = w.home / f"{mine}.streamerz"
    w.click(mine, "Its menu has everything that can be done with it.", "Share as a file", role="Button", button=3,
            action=f"Right-click {mine}")
    w.click("Share as a file", "It says what the file has and where it goes.", "Save as")
    w.click("Save", "The file is there.", file.is_file, role="Button")
    pick(file)
    w.click("Make your own", "The same page a friend would open it from.", "Open a 3D model or a picture")
    w.click("Open a 3D model or a picture", "It says what the file holds, and that nothing is kept before Save.", "Open", seconds=8)
    w.click("Open", "The look is on the drawn head, with a name of its own.", "Another file", role="Button", index=-1, seconds=8)
    time.sleep(1)
    w.picture()
    w.click("Save", "Both are in the gallery.", f"{mine} 2", role="Button", seconds=10)
    w.click(mine, "Its menu again.", "Use on stream", role="Button", button=3, action=f"Right-click {mine}")
    w.click("Use on stream", "It is on stream.", lambda: on() == [f"own:{mine}"])
    w.begin("Scroll down to the camera's settings", "How it follows you says what Automatic does.")
    w.desk.hand("to", *w.at("Blurred room", role="Button"))
    # The first turn of the wheel is the one to answer: the rest only go further.
    w.respond(lambda: w.desk.run("xdotool", "click", "5"))
    w.desk.run("xdotool", "click", "--repeat", "120", "--delay", "4", "5")
    w.check("How it follows you")
    w.click("How it follows you", "Four ways to choose from.", None, role="ComboBox")
    w.begin("Pick Glued, the last one, with the keyboard", "It says what that costs, and how much later the camera shows now.")
    w.respond(lambda: w.desk.run("xdotool", "key", "Down", "Down", "Down", "Return"))
    w.check(lambda: w.ask("StreamerzObsFace", op="status", camera="Lens").get("quality") == "glued")
    time.sleep(1)
    w.picture()
    w.click("Make your own", "Every look can be a start, and an assistant can be asked.", "Ask an assistant")
    w.click("Dog", "A copy of the dog, with every part of it to change.", "Add", role="Button", seconds=8)
    time.sleep(1)
    w.picture()
    w.click("Face filters", "Back in the gallery: nothing was changed, so nothing is asked.", "Make your own", role="Button", index=0)
    w.click("Make your own", "The ways to start again.", "Ask an assistant")
    w.click("Ask an assistant", "The assistant is off, so it asks to turn it on first.", "Turn on and ask")
    w.click("Cancel", "Nothing was turned on.", lambda: not w.has("Turn on and ask"), role="Button")


def make(w):
    if not BUILD:
        raise RuntimeError("Set STREAMERZ_FACE_BUILD to a build of the add-on (docs/JOURNEYS.md)")
    case = w.result["name"]
    glb = Path(os.environ["STREAMERZ_GLB"]) if "STREAMERZ_GLB" in os.environ else model.write(w.home / "Magic hat.glb")
    mine = glb.stem
    if case == "make-picture":
        from PIL import ImageDraw
        picture = Image.new("RGBA", (600, 300))
        pen = ImageDraw.Draw(picture)
        for x in (150, 450):
            pen.ellipse((x - 130, 20, x + 130, 280), fill="#ffd23fff", outline="#222222ff", width=22)
        pen.line((270, 150, 330, 150), fill="#222222ff", width=22)
        glb = w.home / "party glasses.png"
        picture.save(glb)
        mine = "Party glasses"
    pick = files(w, glb)
    module, obs = private_obs(w)
    w.expected += [r"\[WARN\] no tray icon.*", r"\[WARN\] Toast .*", r"\[WARN\] OBS 'OBS': (connection closed|failed to connect).*"]
    w.start(obs={"connections": [{"id": module.CONNECTION, "name": "OBS", "host": "127.0.0.1", "port": w.obs_port, "password": "",
                                  "version": 5, "autoConnect": True, "reconnect": True, "retryInterval": 1}]})
    # A dev run connects to nothing by itself.
    w.ask("StreamerzConnection", kind="obs_connection", itemId=module.CONNECTION, action="connect")
    wait(lambda: "connected and identified" in w.log.read_text(), 15)
    looks = Path(re.search(r"config: (.*)", w.log.read_text())[1]).with_name("faces")

    def on():
        return [layer["key"] for layer in w.ask("StreamerzObsFace", op="status", camera="Lens")["layers"]]

    rested = 0

    def wearing():
        """The drawn person leaves the picture for a while every 8 seconds: this is one with them in it."""
        nonlocal rested
        start = time.monotonic()

        def seen():
            shot = Image.open(io.BytesIO(obs.picture())).convert("RGB")
            red, green, _ = shot.getpixel((shot.width * 2 // 5, shot.height - 8))  # The shirt is teal.
            return green > red + 40
        wait(lambda: not seen(), 10)
        wait(seen, 10)
        time.sleep(1.5)
        w.picture()
        rested += time.monotonic() - start  # Waiting for the drawn person is not part of the walk.

    def head():
        return next(e for e in w.entries("Drawn head") if "Image" in e["role"])

    w.click("Face filters", "The gallery, with Make your own beside the title.", "Make your own", seconds=10)
    began = time.monotonic()
    w.click("Make your own", "It asks for a 3D model or a picture first. A shape or any look of the gallery can be a start too.",
            "Open a 3D model or a picture")
    if case == "make-failure":
        broken = w.home / "broken.glb"
        broken.write_bytes(b"not a model")
        pick(broken)
        w.click("Open a 3D model or a picture", "It says that the model can't be read and how to export it. The choice is still there.",
                "This 3D model can't be read. Export it again as a single .glb file.")
        pick(glb)
    w.click("Open a 3D model or a picture", f"The {mine} sits on the drawn head at a size that fits. Its settings are at the right.",
            "Save", seconds=8)
    time.sleep(1)
    w.picture()
    box = head()
    x, y = box["x"] + box["w"] / 2, box["y"] + box["h"] * .3
    w.drag((x, y), (x + 24, y - 30), "It follows the pointer: a little to the right and up. The sliders moved with it.",
           action="Drag the look on the head")
    time.sleep(1)
    w.picture()
    if case == "make-picture":
        w.click("My camera", "The person's own camera wears it while it is being made. Viewers see nothing.", "Drawn head", role="Button")
        wearing()
        if on():
            w.fail("Trying it on put it on stream")
    if case == "make-failure":
        obs.process.send_signal(signal.SIGKILL)
        obs.process.wait()
        w.observe("OBS crashes", "Nothing is lost: the look and its settings are still there.", "Save")
        w.click("Save", "It says that OBS is not there. The look stays open.", "Connect to OBS on this computer first.")
        module, obs = private_obs(w, again=True)
        w.observe("Start OBS again", "Streamerz connects to it again, and what it said about OBS goes away.",
                  lambda: w.log.read_text().count("connected and identified") > 1 and not w.has("Connect to OBS on this computer first."), 25)
    w.click("Save", "Back in the gallery, with it first, under Your own.", mine, role="Button", seconds=10)
    if on():
        w.fail("Saving put it on stream")
    if case == "make-share":
        return share(w, pick, mine, on)
    w.click(mine, "The person's camera wears it. Viewers still see nothing.", "Use on stream", role="Button", seconds=10)
    wearing()
    if on():
        w.fail("Trying it on put it on stream")
    w.click("Use on stream", "It is on stream, and says so.", lambda: on() == [f"own:{mine}"], role="Button")
    wearing()
    spent = time.monotonic() - began - rested
    w.step["see"] += f" The whole walk took {spent:.0f} s."
    if case == "make" and spent > 60:
        w.fail(f"It took {spent:.0f} s")
    (w.folder / "stream.png").write_bytes(obs.picture())
    folder = looks / mine
    if sorted(p.suffix for p in folder.iterdir()) != sorted([".json", ".png", glb.suffix]):
        w.fail(f"Files left: {sorted(p.name for p in folder.iterdir())}")
    if json.loads((folder / "look.json").read_text()).get("fit") is not True:
        w.fail("It doesn't grow with the face")
    if list(looks.glob(".draft-*")):
        w.fail("A draft was left behind")

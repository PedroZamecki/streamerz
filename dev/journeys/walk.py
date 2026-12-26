"""Drive the private seat. The only UI requests here read the last painted frame."""
import json
import os
from pathlib import Path
import re
import signal
import subprocess as sp
import time
import uuid

from PIL import ImageChops

import harness
from floating import display, Pointer, stop, wait

SIZE = (1280, 900)
# No tray, notification service or accelerated graphics on our isolated desktop.
HEADLESS = (
    r"\[WARN\] no tray icon \(D-Bus connection error: Failed to connect to address .*?/none.*",
    r"\[WARN\] Toast \(Streamerz: stream setup incomplete\): Failed to connect to address .*?/none.*",
    r"\[WARN\] stderr: MESA-EGL: warning: (DRI3 error: Could not get DRI3 device|Ensure your X server supports DRI3 to get accelerated rendering)",
)


def different(before, after):
    return ImageChops.difference(before, after).convert("L").point(lambda v: 255 if v > 10 else 0).getbbox()


class Walk:
    def __init__(self, stack, binary, folder, result):
        self.stack, self.binary, self.folder, self.result = stack, binary, folder, result
        self.expected = list(HEADLESS)
        self.log = folder / "runtime.log"
        env = stack.enter_context(display("x11", size="1280x900"))
        self.desk = Pointer("x11", env, stack, SIZE)
        self.home = Path(env["HOME"])
        self.env = env
        self.obs_port = harness.free_port()
        self.app = self.fake = None
        self.step = None

    def fail(self, reason):
        self.result["errors"].append(f"{len(self.result['steps'])}. {reason}")

    def start(self, setup=False, **more):
        name = uuid.uuid4().hex
        harness.PORT = harness.free_port()
        cfg = self.home / "fixture.json"
        cfg.write_text(json.dumps(dict(instance_name=name, setup_completed=not setup, locale="en_US",
                                       theme="dark", updates="ignore", desktop_colors=False, start_hidden=False,
                                       websockets=dict(port=harness.PORT), http=dict(port=harness.free_port())) | more))
        self.env.update(LP_NUM_THREADS="2", STREAMERZ_DEV="1", STREAMERZ_DEV_PORT=str(harness.PORT), TMPDIR=str(self.home),
                        STREAMERZ_ADDONS=str(self.home))
        with self.log.open("w") as log:
            self.app = sp.Popen([self.binary, "--config", cfg], start_new_session=True,
                                env=self.env, stdout=log, stderr=log)
        self.stack.callback(self.finish)

        def connect():
            if self.app.poll() is not None:
                raise RuntimeError(f"Streamerz exited with code {self.app.returncode}")
            try:
                return harness.Ws(expected_name=name)
            except ConnectionRefusedError:
                return None

        self.connect = connect
        self.ws = wait(connect, 20)
        self.stack.callback(lambda: self.ws.s.close())
        wait(lambda: self.ui("pageready") == "true", 25)
        if not self.desk.wayland:
            # Xvfb has no window manager to give the keyboard to the first window.
            window = self.desk.run("xdotool", "search", "--onlyvisible", "--name", "^Streamerz").splitlines()[-1]
            self.desk.run("xdotool", "windowfocus", window.decode())
        time.sleep(.25)

    def ask(self, request, **params):
        answer = self.ws.ask(dict(request=request, id="journey", **params))
        if answer.get("status") != "ok":
            raise RuntimeError(answer.get("error", answer))
        return answer

    def ui(self, command):
        try:
            return self.ask("StreamerzUi", do=command)["result"]
        except ConnectionError:
            # Enabling HTTP rebinds the servers. Only repeat this read, never the click.
            self.ws.s.close()
            self.ws = wait(self.connect, 4)
            return self.ask("StreamerzUi", do=command)["result"]

    def entries(self, label):
        return json.loads(self.ui("bounds " + label) or "[]")

    def has(self, label):
        return any(e["label"] == label for e in self.entries(label))

    def at(self, label, index=0, role=None):
        def find():
            rows = [e for e in self.entries(label) if e["label"] == label and e["enabled"]
                    and (not role or role in e["role"])]
            if rows and -len(rows) <= index < len(rows):
                e = rows[index]
                return round(e["x"] + e["w"]/2), round(e["y"] + e["h"]/2)
        try:
            return wait(find, 4)
        except TimeoutError:
            raise RuntimeError(f"No visible, enabled control named {label}") from None

    def begin(self, action, expected):
        self.step = dict(do=action, see=expected, images=[])
        self.result["steps"].append(self.step)

    def picture(self, image=None):
        images = self.step["images"]
        file = f"{len(self.result['steps']):02}-{len(images)+1}.png"
        (image or self.desk.look()).save(self.folder / file, compress_level=2)
        images.append(file)

    def check(self, until, seconds=6):
        if isinstance(until, str):
            self.at(until)
        elif until:
            try:
                wait(until, seconds)
            except TimeoutError:
                raise RuntimeError("No result, or still busy. " + self.step["see"]) from None
        # Let the dialog transition finish after the separate first-response measurement.
        time.sleep(.35)
        self.picture()
        if self.app.poll() is not None:
            raise RuntimeError("Streamerz exited unexpectedly")
        overflow = self.ui("overflow")
        if overflow not in ("", "[]", "none"):
            self.fail(f"Cut off: {overflow}")

    def observe(self, action, expected, until=None, seconds=8):
        self.begin(action, expected)
        self.check(until, seconds)

    def respond(self, action):
        before = self.desk.look()
        start = time.monotonic()
        action()
        while True:
            frame = self.desk.look()
            elapsed = time.monotonic() - start
            if different(before, frame):
                self.step["ms"] = f"First change {round(1000*elapsed)} ms"
                if elapsed > .2:
                    self.fail(self.step["ms"])
                return
            if elapsed >= .2:
                self.fail("No visible response within 200 ms")
                return
            time.sleep(.01)

    def click(self, label, expected, until, *, index=0, role=None, action=None, button=1, seconds=6):
        self.begin(action or f"Click {label}", expected)
        x, y = self.at(label, index, role) if isinstance(label, str) else label
        if not (0 <= x < SIZE[0] and 0 <= y < SIZE[1]):
            raise RuntimeError(f"{label} is outside the screen")
        self.desk.hand("to", x, y)
        time.sleep(.25)  # The hover is drawn first, so only the click is measured.
        self.respond(lambda: self.desk.run("xdotool", "click", "--delay", "0", str(button)))
        self.check(until, seconds)

    def drag(self, start, end, expected, until=None, *, action, seconds=6):
        """Takes hold at one point and lets go at another, both on the screen."""
        self.begin(action, expected)
        self.desk.hand("to", *start)
        time.sleep(.25)
        self.desk.hand("down")
        middle = [round(a + (b - a) / 2) for a, b in zip(start, end)]

        def move():
            for x, y in (middle, end):
                self.desk.hand("to", x, y)
                time.sleep(.02)
        self.respond(move)
        self.desk.hand("up")
        self.check(until, seconds)

    def type(self, label, value):
        self.begin(f"Enter {value} in {label}", f"The {label} field reads {value}.")
        self.desk.hand("to", *self.at(label, role="TextInput"))
        self.desk.hand("down")
        self.desk.hand("up")
        time.sleep(.08)
        self.desk.run("xdotool", "key", "ctrl+a")
        time.sleep(.35)  # Let the selection be drawn, so only the typing is measured.
        # The first letter is the one to answer: look while the rest is still being typed.
        typing = []
        self.respond(lambda: typing.append(sp.Popen(["xdotool", "type", "--delay", "3", value], env=self.desk.env)))
        if typing[0].wait(8):
            raise RuntimeError("xdotool could not type")
        self.check(None)

    def quit(self):
        self.begin("Click Quit", "Streamerz and its windows disappear. No process stays behind.")
        self.desk.hand("to", *self.at("Quit"))
        time.sleep(.1)
        self.respond(lambda: self.desk.run("xdotool", "mousedown", "1", "mouseup", "1"))
        if self.app.wait(6):
            self.fail("Abnormal exit")
        time.sleep(.3)
        self.picture()

    def finish(self):
        if self.app.poll() is None:
            self.fail("Did not quit normally")
            stop(self.app)
        # Only the new process group started above. Include children reparented on exit, but not the ones that ended
        # and wait for whoever runs this to say so.
        left = sp.run(["ps", "-e", "-o", "pgid=,stat=,comm="], capture_output=True, text=True).stdout.split("\n")
        left = [line.split(None, 2)[2] for line in left if line.split()[:1] == [str(self.app.pid)] and line.split()[1][0] != "Z"]
        if left:
            self.fail("Process left after exit: " + ", ".join(left))
            os.killpg(self.app.pid, signal.SIGKILL)
        for crash in self.home.rglob("crash-*.txt"):
            (self.folder / crash.name).write_bytes(crash.read_bytes())
            self.fail("Crash report found")
        for line in self.log.read_text(errors="replace").splitlines():
            if re.search(r"\[(WARN|ERROR)\]", line) and not any(re.fullmatch(p, line) for p in self.expected):
                self.fail(line)

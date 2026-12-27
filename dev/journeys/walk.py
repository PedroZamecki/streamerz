"""Drive the private seat. The only UI requests here read the last painted frame."""
from contextlib import suppress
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
from floating import private_desktop, Pointer, stop, wait

SIZE = (1280, 900)
# No tray, notification service or accelerated graphics on our isolated desktop.
HEADLESS = (
    r"\[WARN\] no tray icon \(D-Bus connection error: Failed to connect to address .*?/none.*",
    r"\[WARN\] Toast \(Streamerz: stream setup incomplete\): Failed to connect to address .*?/none.*",
    r"\[WARN\] stderr: MESA-EGL: warning: (DRI3 error: Could not get DRI3 device|Ensure your X server supports DRI3 to get accelerated rendering)",
)


# A desktop's bus of its own, with no service to start: nothing of the real desktop answers there.
BUS = """<!DOCTYPE busconfig PUBLIC "-//freedesktop//DTD D-Bus Bus Configuration 1.0//EN"
 "http://www.freedesktop.org/standards/dbus/1.0/busconfig.dtd">
<busconfig><type>session</type><listen>unix:path={path}</listen><auth>EXTERNAL</auth>
<policy context="default"><allow send_destination="*" eavesdrop="true"/><allow eavesdrop="true"/><allow own="*"/></policy>
</busconfig>"""
BARE_BUS = (
    r"\[WARN\] no tray icon .*",
    r"\[WARN\] Toast \(Streamerz: stream setup incomplete\): .*",
)


# Each wtype plugs in a keyboard, and the window has to learn of it first: the time doesn't count as an answer's.
PLUGGED = ("-s", "120")


def different(before, after):
    return ImageChops.difference(before, after).convert("L").point(lambda v: 255 if v > 10 else 0).getbbox()


class Walk:
    def __init__(self, stack, binary, folder, result, desktop="x11"):
        self.stack, self.binary, self.folder, self.result = stack, binary, folder, result
        self.expected = list(HEADLESS)
        self.log = folder / "runtime.log"
        env, size, scale, self.ctl = private_desktop(stack, desktop, SIZE)
        self.desk = Pointer(desktop, env, stack, size, scale)
        if desktop == "composite":
            self.desk.composite()
        self.home = Path(env["HOME"])
        self.env = env
        self.obs_port = harness.free_port()
        self.app = self.fake = None
        self.step = None

    def bus(self):
        """What a person's desktop has and web pages use. Call it before start()."""
        path, config = self.home / "bus", self.home / "bus.conf"
        config.write_text(BUS.format(path=path))
        daemon = sp.Popen(["dbus-daemon", f"--config-file={config}", "--nofork"], env=self.env)
        self.stack.callback(stop, daemon)
        wait(path.exists)
        self.env["DBUS_SESSION_BUS_ADDRESS"] = f"unix:path={path}"
        self.expected += BARE_BUS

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
        if self.desk.wayland:
            time.sleep(5 if self.ctl else 1)  # The desktop gives the window its place and its size, and Hyprland a notice.
        if self.ctl:
            # Its test desktop has windows of a small size. Take the one a person would.
            for order in ("resize({ x = 1240, y = 820", "move({ x = 148, y = 30"):
                self.desk.run("hyprctl", "dispatch", f"hl.dsp.window.{order}, relative = false }})")
            time.sleep(1)

    def offset(self):
        """A program isn't told where it is on Wayland, and GPUI makes a place up. The desktop knows."""
        if not self.desk.wayland:
            return 0, 0
        at = (0, 0)  # Sway gives it all of the screen.
        if self.ctl:
            at = wait(lambda: next((c for c in self.ctl("clients") if "Streamerz" in c["title"]), None))["at"]
        origin = re.search(r"at (-?[.0-9]+),(-?[.0-9]+)", self.ui("windows"))
        return tuple(x - float(y) for x, y in zip(at, origin.groups()))

    def keys(self, *keys):
        if self.desk.wayland:
            cmd = ["wtype", *PLUGGED, *[part for key in keys for part in ("-k", key, "-s", "40")]]
            sp.Popen(cmd, env=self.desk.env)
        else:
            self.desk.run("xdotool", "key", *keys)

    def press(self, button=1):
        if self.desk.wayland:
            assert button == 1
            self.desk.hand("down")
            self.desk.hand("up")
        else:
            self.desk.run("xdotool", "click", "--delay", "0", str(button))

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
                e, offset = rows[index], self.offset()
                return round(offset[0] + e["x"] + e["w"]/2), round(offset[1] + e["y"] + e["h"]/2)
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

    def respond(self, action, typed=False):
        lag = int(PLUGGED[1]) / 1000 if typed and self.desk.wayland else 0
        before = self.desk.look()
        start = time.monotonic()
        action()
        while True:
            frame = self.desk.look()
            elapsed = max(0, time.monotonic() - start - lag)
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
        if not (0 <= x < self.desk.size[0] and 0 <= y < self.desk.size[1]):
            raise RuntimeError(f"{label} is outside the screen")
        self.desk.hand("to", x, y)
        time.sleep(.25)  # The hover is drawn first, so only the click is measured.
        self.respond(lambda: self.press(button))
        self.check(until, seconds)

    def drag(self, start, end, expected, until=None, *, action, seconds=6):
        """Takes hold at one point and lets go at another, both on the screen."""
        self.begin(action, expected)
        self.desk.hand("to", *start)
        time.sleep(.25)
        self.desk.hand("down")

        def move():
            # By steps, as a mouse: Hyprland tells no movement for a jump to a place.
            for _ in range(4):
                self.desk.hand("by", *[(b - a) / 4 for a, b in zip(start, end)])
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
        if self.desk.wayland:
            self.desk.run("wtype", *PLUGGED, "-M", "ctrl", "-k", "a", "-m", "ctrl")
        else:
            self.keys("ctrl+a")
        time.sleep(.35)  # Let the selection be drawn, so only the typing is measured.
        # The first letter is the one to answer: look while the rest is still being typed.
        typing = []
        cmd = ["wtype", *PLUGGED, "-d", "3", value] if self.desk.wayland else ["xdotool", "type", "--delay", "3", value]
        self.respond(lambda: typing.append(sp.Popen(cmd, env=self.desk.env)), typed=True)
        if typing[0].wait(8):
            raise RuntimeError("xdotool could not type")
        self.check(None)

    def quit(self):
        self.begin("Click Quit", "Streamerz and its windows disappear. No process stays behind.")
        self.desk.hand("to", *self.at("Quit"))
        time.sleep(.1)
        self.respond(self.press)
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
            with suppress(ProcessLookupError):
                os.killpg(self.app.pid, signal.SIGKILL)
        for crash in self.home.rglob("crash-*.txt"):
            (self.folder / crash.name).write_bytes(crash.read_bytes())
            self.fail("Crash report found")
        for line in self.log.read_text(errors="replace").splitlines():
            if re.search(r"\[(WARN|ERROR)\]", line) and not any(re.fullmatch(p, line) for p in self.expected):
                self.fail(line)

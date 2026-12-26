#!/usr/bin/env python3
"""Checks the floating chat on Windows, in about 20 seconds. Needs Python 3, nothing else.

    python dev/windows-floating.py floating.exe

The program is the small one (`cargo xwin build --profile fast -p streamerz-floating --example floating --features
streamerz-floating/test-support --target x86_64-pc-windows-msvc`, with the `assets` folder beside it) or a whole
Streamerz.exe built with dev-ui. It opens a white window of its own over the main screen, and only that window and the
chat get clicks: it stops if any other is under the mouse. Leave the mouse and the keyboard alone until it says it passed.
"""
import base64
import ctypes as c
from ctypes import wintypes as w
import os
from pathlib import Path
import sys
import tempfile
import time

from floating import Surface

user = c.WinDLL("user32", use_last_error=True)
gdi = c.WinDLL("gdi32", use_last_error=True)
handle = w.HANDLE
ptr = c.c_ssize_t
callback = c.WINFUNCTYPE(ptr, w.HWND, w.UINT, c.c_size_t, ptr)


def api(lib, name, result, *args):
    f = getattr(lib, name)
    f.restype, f.argtypes = result, args
    return f


window = api(user, "CreateWindowExW", handle, w.DWORD, w.LPCWSTR, w.LPCWSTR, w.DWORD,
             c.c_int, c.c_int, c.c_int, c.c_int, handle, handle, handle, handle)
show = api(user, "ShowWindow", w.BOOL, handle, c.c_int)
focus = api(user, "SetForegroundWindow", w.BOOL, handle)
foreground = api(user, "GetForegroundWindow", handle)
destroy = api(user, "DestroyWindow", w.BOOL, handle)
getdc = api(user, "GetDC", handle, handle)
release = api(user, "ReleaseDC", c.c_int, handle, handle)
pixel = api(gdi, "GetPixel", w.DWORD, handle, c.c_int, c.c_int)
at = api(user, "WindowFromPoint", handle, w.POINT)
owner = api(user, "GetWindowThreadProcessId", w.DWORD, handle, c.POINTER(w.DWORD))
subclass = api(user, "SetWindowLongPtrW", ptr, handle, c.c_int, ptr)
call = api(user, "CallWindowProcW", ptr, ptr, handle, w.UINT, c.c_size_t, ptr)
style = api(user, "GetWindowLongPtrW", ptr, handle, c.c_int)
affinity = api(user, "GetWindowDisplayAffinity", w.BOOL, handle, c.POINTER(w.DWORD))
cursor = api(user, "GetCursorPos", w.BOOL, c.POINTER(w.POINT))
capture = api(user, "GetCapture", handle)
visible = api(user, "IsWindowVisible", w.BOOL, handle)
place = api(user, "SetWindowPos", w.BOOL, handle, handle, c.c_int, c.c_int, c.c_int, c.c_int, w.UINT)
rect = api(user, "GetWindowRect", w.BOOL, handle, c.POINTER(w.RECT))
find = api(user, "FindWindowW", handle, w.LPCWSTR, w.LPCWSTR)
clicks = []
# Four frames, ten a second.
MOVING = base64.b64decode(
    "R0lGODlhHAAcAIEAAAAAAP/MMyIiIgAAACH/C05FVFNDQVBFMi4wAwEAAAAh+QQJCgAAACwAAAAAHAAcAAAIcQABCBxIsKDBgwgTKlwIIIDDhw"
    "EYHoRI0aFEgRUzWlyosaPCjiARghw5caTHgiZJEnwooKWAlA9XsnQJMybGmS1rbmyI86XOgTpP8gxaESjRojePQpSpNCJTpQabljwqkujHnxxh"
    "XhyqcetTm17DDgwIACH5BAkKAAAALAIAAgAZABkAgQAAAP/MMyIiIgAAAAhdAAEIHDgwgMGDAQgqXAgAoUODDBU+nAgxIsWLDC9qlKhxY8GOGA"
    "WC7CjyoYCTAkA2nIgy5UiWKF/CPCmzps2bOHNSXKmzZE+fNwn+/GgzY82IPFUiBTpx6cKmEQMCACH5BAkKAAAALAIAAgAZABkAgQAAAP/MMyIi"
    "IgAAAAhdAAEIHDgwgMGDAQgqXAgAoUODDBU+nAgxIsWLDC9qlKhxY8GOGAWC7ChSo4CTAig27Igy5ciJLV/CRCmzps2bOHMiXKmzZE+fNwn+/G"
    "gzY82IPEEiJapyKUeHSAMCACH5BAkKAAAALAIAAgAZABkAgQAAAP/MMyIiIgAAAAheAAEIHDgwgMGDAQgqXAgAoUODDBU+nAgxIsWLDC9qlKhx"
    "Y8GOGAWC7ChyZAABKAUgbGjyZMqWD1OqhIlQJs2bOHPq3LgzIUudH3ESBDr0ZkaYEX+CTBqUItOFE5MGBAA7")


@callback
def scene_proc(hwnd, message, key, data):
    if message == 0x84:
        # A plain STATIC lets clicks through to what is behind it.
        return 1
    if message == 0x201:
        clicks.append(hwnd)
    return call(original, hwnd, message, key, data)


def pump(duration):
    end = time.monotonic() + duration
    msg = w.MSG()
    while time.monotonic() < end:
        while user.PeekMessageW(c.byref(msg), None, 0, 0, 1):
            user.TranslateMessage(c.byref(msg))
            user.DispatchMessageW(c.byref(msg))
        time.sleep(.005)


def sample(point):
    dc = getdc(None)
    try:
        return pixel(dc, point.x, point.y)
    finally:
        release(None, dc)


def press(down):
    user.mouse_event(2 if down else 4, 0, 0, 0, 0)


def to(point, expected):
    assert user.SetCursorPos(point.x, point.y)
    pump(.05)
    assert foreground() == game and at(point) == expected, "another window is there"


def click(point, expected):
    assert foreground() == game and at(point) == expected and not capture(), "another window is there"
    to(point, expected)
    press(True)
    press(False)
    pump(.14)


def test(binary, env, folder):
    scale = user.GetDpiForSystem() / 96
    point = lambda x, y: w.POINT(round(x * scale), round(y * scale))
    # In the newest line after its words, high in the empty part, and in the bar of an unlocked window.
    inside, clear, bar = point(425, 498), point(90, 82), point(200, 38)
    white = sample(inside)
    assert sample(clear) == sample(bar) == white and at(inside) == at(clear) == game, "the test window is covered"
    app = Surface(binary, env)
    opts = dict(locked=True, seconds=2, opacity=75, x=32, y=32, width=400, height=480)

    def tell(**changes):
        opts.update(changes)
        app.send(settings=opts, title="Floating chat", lockLabel="Lock")

    def until(what, check, seconds=3):
        end = time.monotonic() + seconds
        while not check():
            assert app.app.poll() is None, f"it ended: {what}"
            assert time.monotonic() < end, what
            pump(.02)

    def line(text, **more):
        app.send(line={"user": "Sam", "platform": "twitch", "text": text, **more})

    def step(name):
        print("passed:", name, flush=True)

    try:
        tell()
        until("it never started", lambda: app.events)
        print("screens:", app.events[0]["screens"], "scale:", scale)
        chat = find("Streamerz Chat", None)
        pid = w.DWORD()
        owner(chat, c.byref(pid))
        assert pid.value == app.app.pid, "another floating chat is open: close it first"
        pump(.2)
        assert not visible(chat), "an empty window is on the screen"
        line("Click through this message")
        until("no line came", lambda: sample(inside) != white)
        pump(.3)
        assert sample(clear) == white, "something hides the scene above the line"
        assert 20 < sample(inside) & 255 < 200, "the scene doesn't show through the line"
        assert foreground() == game, "it took the keyboard"
        assert style(chat, -20) & 0x080800A8 == 0x080800A8, "not topmost, layered, see-through to clicks, a tool window"
        step("see-through, on top, no focus, out of the taskbar")
        click(inside, game)
        assert clicks == [game]
        step("clicks reach the game")
        until("the line stayed", lambda: sample(inside) == white, 5)
        until("the window stayed", lambda: not visible(chat))
        n = len(app.frames)
        assert 6 <= n <= 11, f"{n} frames for one line that came and went"
        pump(1)
        assert len(app.frames) == n, "drew with nothing to show"
        step("fades, and draws nothing after")

        started = time.monotonic()
        for i in range(400):
            line(f"Message number {i}")
            time.sleep(.001)
        pump(.3)
        most = (time.monotonic() - started) / .03 + 2
        assert n < len(app.frames) <= n + most, f"{len(app.frames) - n} frames, at most {most:.0f}"
        step("a flood is drawn in batches")
        moving = Path(folder) / "moving.gif"
        moving.write_bytes(MOVING)
        tell(seconds=300)
        app.send(clear=True, line={"user": "Sam", "platform": "kick", "parts": [{"e": "Move", "u": "https://t/move"}],
                                   "files": {"https://t/move": str(moving)}})
        pump(.4)
        n = len(app.said)
        pump(1)
        drawn = [frame["drawn"] for frame in app.said[n:]]
        assert 7 <= len(drawn) <= 12 and max(drawn) < (45 * scale) ** 2, drawn
        app.send(clear=True)
        step("a moving emote draws only itself")

        line("Now locked and unlocked")
        until("no line came", lambda: sample(inside) != white)
        for _ in range(3):
            tell(locked=False)
            until("the bar isn't there", lambda: sample(bar) & 255 < 80)
            tell(locked=True)
            until("the bar stays after locking", lambda: sample(bar) == white and sample(clear) == white)
        tell(locked=False)
        until("the bar isn't there", lambda: sample(bar) & 255 < 80)
        click(point(200, 250), chat)
        assert clicks == [game] and foreground() == game, "a click went through, or it took the keyboard"
        step("locks and unlocks")
        for start, by, wanted in [((130, 47), (100, 60), (132, 92, 400, 480)), ((531, 571), (60, 40), (132, 92, 460, 520))]:
            told = len(moves(app))
            to(point(*start), chat)
            press(True)
            for i in range(1, 11):
                spot = point(start[0] + by[0] * i / 10, start[1] + by[1] * i / 10)
                user.SetCursorPos(spot.x, spot.y)
                pump(.03)
            press(False)
            until("the drag wasn't told", lambda: len(moves(app)) > told)
            found = tuple(moves(app)[-1][k] for k in ("x", "y", "width", "height"))
            assert all(abs(a - b) <= 2 for a, b in zip(found, wanted)), (found, wanted)
            opts.update(zip(("x", "y", "width", "height"), found))
        box = w.RECT()
        rect(chat, c.byref(box))
        assert abs(box.right - box.left - 460 * scale) <= 3 * scale, "the window isn't as large as it says"
        right, top = opts["x"] + opts["width"], opts["y"] + 17
        click(point(right - 60, top), chat)
        until("Lock did nothing", lambda: any(e.get("lock") for e in app.events))
        click(point(right - 17, top), chat)
        until("Close did nothing", lambda: any(e.get("hide") for e in app.events))
        assert foreground() == game
        step("drags, resizes, Lock and Close")

        # A game that is topmost itself, over the chat.
        tell(locked=True, x=32, y=32, width=400, height=480)
        app.send(clear=True)
        line("Above")
        until("no line came", lambda: sample(inside) != white)
        place(game, handle(-1), 0, 0, 0, 0, 0x13)
        other = window(0, "STATIC", "Streamerz test front", 0x80000000, 0, 0, 1, 1, None, None, None, None)
        show(other, 5)
        focus(other)
        pump(.1)
        focus(game)
        until("it stayed under a topmost game", lambda: sample(inside) != white)
        destroy(other)
        assert foreground() == game
        step("comes back above a topmost game")

        tell(excludeCapture=True)
        end = time.monotonic() + 1
        while time.monotonic() < end and app.app.poll() is None:
            pump(.05)
        if {"unavailable": "capture"} in app.events:
            print("NOT AVAILABLE: this Windows refuses to keep the chat out of captures. The app hides it and says so.")
        else:
            policy = w.DWORD()
            assert affinity(chat, c.byref(policy)) and policy.value == 0x11, policy.value
            print("kept out of captures:", "yes" if sample(inside) == white else
                  "Windows agreed. This way of reading the screen still sees it: check in OBS")
        print("All passed. By hand: a second screen with another scale, unplugging it, sleep, and a real game.")
    finally:
        app.close()


def moves(app):
    return [e["move"] for e in app.events if "move" in e]


if __name__ == "__main__":
    user.SetProcessDpiAwarenessContext(c.c_void_p(-4))
    saved = w.POINT()
    cursor(c.byref(saved))
    # SS_WHITERECT in an unowned, borderless popup on the primary screen.
    game = window(0, "STATIC", "Streamerz test scene", 0x80000006, 0, 0,
                  user.GetSystemMetrics(0), user.GetSystemMetrics(1), None, None, None, None)
    assert game
    try:
        original = subclass(game, -4, c.cast(scene_proc, c.c_void_p).value)
        assert original
        show(game, 5)
        # Up without the keyboard, which Windows may not give to a program started from behind: a click on it does.
        for order in (-1, -2):
            place(game, handle(order), 0, 0, 0, 0, 0x13)
        focus(game)
        pump(.35)
        if foreground() != game:
            middle = w.POINT(user.GetSystemMetrics(0) // 2, user.GetSystemMetrics(1) // 2)
            assert at(middle) == game and user.SetCursorPos(middle.x, middle.y), "another window is there"
            pump(.05)
            assert at(middle) == game, "another window is there"
            press(True)
            press(False)
            pump(.35)
            clicks.clear()
        assert foreground() == game, "Windows kept another window in front"
        with tempfile.TemporaryDirectory() as folder:
            env = dict(os.environ, HOME=folder, USERPROFILE=folder, APPDATA=folder, LOCALAPPDATA=folder,
                       XDG_CONFIG_HOME=folder, XDG_CACHE_HOME=folder, XDG_RUNTIME_DIR=folder,
                       XDG_DATA_HOME=folder, XDG_STATE_HOME=folder)
            env.pop("STREAMERZ_CONFIG", None)
            test(Path(sys.argv[1]).resolve(), env, folder)
    finally:
        destroy(game)
        user.SetCursorPos(saved.x, saved.y)

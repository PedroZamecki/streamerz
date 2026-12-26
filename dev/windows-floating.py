#!/usr/bin/env python3
"""Run from a Windows console with Python 3 and a dev-ui build.

python dev/windows-floating.py target/fast/Streamerz.exe
Only our small test scene and the floating surface receive input. Run on an
unobstructed desktop. Stops before clicking if a different window is there.
"""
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
clicks = []


@callback
def scene_proc(hwnd, message, key, data):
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


def click(point, expected):
    assert foreground() == game and at(point) == expected and not capture()
    assert user.SetCursorPos(point.x, point.y)
    pump(.05)
    assert foreground() == game and at(point) == expected
    user.mouse_event(2, 0, 0, 0, 0)
    user.mouse_event(4, 0, 0, 0, 0)
    pump(.14)


def test(binary, env):
    scale = user.GetDpiForSystem() / 96
    point = lambda x, y: w.POINT(round(x * scale), round(y * scale))
    inside = point(417, 493)
    clear = point(90, 82)
    before = sample(inside)
    background = sample(clear)
    assert at(inside) == game and at(clear) == game
    app = Surface(binary, env)
    try:
        opts = dict(locked=True, seconds=3, opacity=70, x=32, y=32, width=400, height=480)
        app.send(settings=opts, title="Floating chat", lockLabel="Lock")
        app.send(line={"user": "Sam", "text": "Good luck!", "platform": "kick"})
        for _ in range(100):
            pump(.03)
            if sample(inside) != before:
                break
        assert app.frames and foreground() == game
        assert sample(clear) == background, "transparent area hid the scene"
        assert 20 < sample(inside) & 255 < 200, "row was not blended above the game"
        click(inside, game)
        assert clicks == [game]
        pump(3.4)
        assert sample(inside) == before and len(app.frames) >= 5
        n = len(app.frames)
        pump(1)
        assert len(app.frames) == n, "rendered while quiet"
        opts.update(locked=False, excludeCapture=True)
        app.send(settings=opts, title="Floating chat", lockLabel="Lock")
        pump(.4)
        header = point(382, 47)
        chat = at(header)
        pid = w.DWORD()
        owner(chat, c.byref(pid))
        assert pid.value == app.app.pid and foreground() == game
        flags = style(chat, -20)
        assert flags & 0x08080088 == 0x08080088, "not a topmost, layered, no-activate tool window"
        policy = w.DWORD()
        assert affinity(chat, c.byref(policy)) and policy.value == 0x11
        click(header, chat)
        assert clicks == [game] and foreground() == game
        assert any(event.get("lock") for event in app.events)
        print("Windows alpha, focus, stacking, click-through, lock, exclusion, fade and idle passed")
    finally:
        app.close()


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
        focus(game)
        pump(.35)
        assert foreground() == game
        with tempfile.TemporaryDirectory() as folder:
            env = dict(os.environ, HOME=folder, USERPROFILE=folder, APPDATA=folder, LOCALAPPDATA=folder,
                       XDG_CONFIG_HOME=folder, XDG_CACHE_HOME=folder, XDG_RUNTIME_DIR=folder,
                       XDG_DATA_HOME=folder, XDG_STATE_HOME=folder)
            env.pop("STREAMERZ_CONFIG", None)
            test(Path(sys.argv[1]).resolve(), env)
    finally:
        destroy(game)
        user.SetCursorPos(saved.x, saved.y)

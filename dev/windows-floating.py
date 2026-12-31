#!/usr/bin/env python3
"""Checks the floating windows on Windows, in about three minutes. Needs Python 3.10, nothing else.

    python dev/windows-floating.py floating.exe --app Streamerz.exe --out pictures

The program is the small one (`cargo xwin build --profile fast -p streamerz-floating --example floating --features
streamerz-floating/test-support --target x86_64-pc-windows-msvc`, with the `assets` folder beside it) or a whole
Streamerz.exe built with dev-ui. It opens a white window of its own over the main screen, and only that window and the
window under test get clicks: it stops if any other is under the mouse. Then it does the same with a web page (which
needs WebView2) and with pages made as the chats of Twitch, YouTube and Kick are. It says how far each window trails the
mouse and what each costs. `--app` then makes windows in Streamerz itself (`dev/windows-floating-app.py`). `--only chat`,
`web`, `chats` or `app` does one of them. What it said is in result.txt beside the pictures. Leave the mouse and the
keyboard alone until it says Done.
"""
import argparse
import struct
import subprocess as sp
import sys
import traceback
import zlib
import base64
import json
import ctypes as c
from ctypes import wintypes as w
import os
from pathlib import Path
from statistics import median
import tempfile
import time

from floating import Surface
from floating_pages import CHATS, HIGH, MEDIA, WIDE, judge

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
is_visible = api(user, "IsWindowVisible", w.BOOL, handle)
attribute = api(c.WinDLL("dwmapi"), "DwmGetWindowAttribute", c.c_long, handle, w.DWORD, c.POINTER(w.DWORD), w.DWORD)
place = api(user, "SetWindowPos", w.BOOL, handle, handle, c.c_int, c.c_int, c.c_int, c.c_int, w.UINT)
rect = api(user, "GetWindowRect", w.BOOL, handle, c.POINTER(w.RECT))
find = api(user, "FindWindowW", handle, w.LPCWSTR, w.LPCWSTR)
ancestor = api(user, "GetAncestor", handle, handle, w.UINT)
kernel = c.WinDLL("kernel32", use_last_error=True)
flush = api(c.WinDLL("dwmapi"), "DwmFlush", c.c_long)
opened = api(kernel, "OpenProcess", handle, w.DWORD, w.BOOL, w.DWORD)
closed = api(kernel, "CloseHandle", w.BOOL, handle)
times = api(kernel, "GetProcessTimes", w.BOOL, handle, *[c.POINTER(c.c_uint64)] * 4)
memory = api(kernel, "K32GetProcessMemoryInfo", w.BOOL, handle, handle, w.DWORD)
snapshot = api(kernel, "CreateToolhelp32Snapshot", handle, w.DWORD, w.DWORD)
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


def visible(hwnd):
    """Windows calls one visible that it doesn't draw, such as those of another virtual desktop."""
    cloaked = w.DWORD()
    return is_visible(hwnd) and (attribute(hwnd, 14, c.byref(cloaked), 4) or not cloaked.value)  # DWMWA_CLOAKED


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


def top(point):
    """The window there, not the part of it. A page is made of windows of the browser."""
    return ancestor(at(point), 2)  # GA_ROOT


def to(point, expected):
    assert user.SetCursorPos(point.x, point.y)
    pump(.05)
    assert foreground() == game and top(point) == expected, "another window is there"


def click(point, expected):
    assert foreground() == game and top(point) == expected and not capture(), "another window is there"
    to(point, expected)
    press(True)
    press(False)
    pump(.14)


compatible = api(gdi, "CreateCompatibleDC", handle, handle)
dib = api(gdi, "CreateDIBSection", handle, handle, handle, w.UINT, c.POINTER(handle), handle, w.DWORD)
select = api(gdi, "SelectObject", handle, handle, handle)
blit = api(gdi, "BitBlt", w.BOOL, handle, c.c_int, c.c_int, c.c_int, c.c_int, handle, c.c_int, c.c_int, w.DWORD)
delete = api(gdi, "DeleteObject", w.BOOL, handle)
delete_dc = api(gdi, "DeleteDC", w.BOOL, handle)
above = api(user, "GetWindow", handle, handle, w.UINT)


def grab(left, top, width, height, check=lambda: None):
    """Four bytes a point of the screen itself: a window's own surface doesn't have the ones over it."""
    screen = getdc(None)
    dc = compatible(screen)
    data = handle()
    header = c.create_string_buffer(struct.pack("<IiiHH6I", 40, width, -height, 1, 32, 0, 0, 0, 0, 0, 0))
    bitmap = dib(screen, header, 0, c.byref(data), None, 0)
    old = select(dc, bitmap)
    try:
        if not bitmap or not old or not blit(dc, 0, 0, width, height, screen, left, top, 0x40CC0020):
            raise c.WinError(c.get_last_error())
        gdi.GdiFlush()
        check()
        return c.string_at(data, width * height * 4)
    finally:
        select(dc, old)
        delete(bitmap)
        delete_dc(dc)
        release(None, screen)


def picture(folder, name, chat, scale, opts, also=None):
    """Only the test scene, while unobscured except by the window under test."""
    if folder is None:
        return
    area = w.RECT()
    if opts.get("excludeCapture") or foreground() not in (game, also) or not rect(game, c.byref(area)):
        raise RuntimeError("The test scene is unavailable")
    width = min(round(720 * scale), area.right - area.left)
    height = min(round(660 * scale), area.bottom - area.top)
    if area.left != 0 or area.top != 0 or min(width, height) <= 0:
        raise RuntimeError("The test scene moved")

    def check():
        top = above(game, 3)  # GW_HWNDPREV
        while top:
            bounds = w.RECT()
            if top not in (chat, also) and visible(top) and (not rect(top, c.byref(bounds)) or (
                    bounds.right > 0 and bounds.bottom > 0 and bounds.left < width and bounds.top < height)):
                raise RuntimeError("Another window covers the test scene")
            top = above(top, 3)

    check()
    raw = grab(0, 0, width, height, check)
    # Compress after releasing the mouse so writing a file never delays a drag.
    captures.append((folder / (name + ".png"), width, height, raw))


def save_pictures():
    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))

    for path, width, height, raw in captures:
        rgb = bytearray(width * height * 3)
        for i in range(3):
            rgb[i::3] = raw[2-i::4]
        stride = width * 3
        lines = b"".join(b"\0" + rgb[y:y+stride] for y in range(0, len(rgb), stride))
        header = struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0)
        path.write_bytes(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header)
                         + chunk(b"IDAT", zlib.compress(lines, 1)) + chunk(b"IEND", b""))
    captures.clear()


def test(binary, env, folder, out):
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
        for layout in ("compact", "bubble", "default"):
            for locked in (True, False):
                tell(locked=locked, look=layout, excludeCapture=False)
                pump(.18)
                picture(out, layout + ("-locked" if locked else "-unlocked"), chat, scale, opts)
            save_pictures()
        tell(locked=True)
        pump(.15)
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
            try:
                for i in range(1, 11):
                    spot = point(start[0] + by[0] * i / 10, start[1] + by[1] * i / 10)
                    if foreground() != game or at(spot) not in (game, chat):
                        raise RuntimeError("Another window is there")
                    assert user.SetCursorPos(spot.x, spot.y)
                    pump(.03)
                    picture(out, ("drag" if start[0] == 130 else "resize") + f"-{i:02}", chat, scale, opts)
            finally:
                press(False)
            save_pictures()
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

        # Its messages are styled in it. One fast pull of the names' column, and the core is told once.
        looks = lambda: [e["look"] for e in app.events if "look" in e]
        tell(locked=False, x=32, y=32, width=400, height=480, look="columns", design={})
        app.send(clear=True, line={"text": "Pull the edge", "user": "Sam", "platform": "twitch"}, style=True)
        pump(.4)
        picture(out, "styling", chat, scale, opts)
        told = len(looks())
        to(point(162, 496), chat)
        press(True)
        pump(.03)
        to(point(238, 496), chat)
        press(False)
        until("the column wasn't told", lambda: len(looks()) > told)
        pump(.2)
        wide = looks()[-1]["design"]["nameWidth"]
        assert 47 <= wide <= 53 and len(looks()) == told + 1, (wide, len(looks()) - told)
        assert foreground() == game, "styling took the keyboard"
        for look in ("retro", "desk", "cards", "columns"):
            tell(locked=True, look=look, design={})
            pump(.2)
            picture(out, "look-" + look, chat, scale, opts)
        save_pictures()
        tell(locked=False, look="default", design={})
        step("styled in its own window")

        tell(x=32, y=32, width=400, height=480, opacity=100)
        pump(.3)
        trail("the chat, moved", point(130, 47), scale, 0, [point(0, 58).y], ours=(chat,))
        tell(x=32, y=32)
        pump(.2)
        trail("the chat, resized", point(431, 300), scale, 1, [point(0, 58).y], ours=(chat,))
        tell(x=32, y=32, width=400, height=480, opacity=75, locked=True)

        pump(.5)
        assert cost("a still chat", app, 5) < .5, "a still chat costs something"
        count = iter(range(1000))
        cost("20 messages a second", app, 5, lambda: line(f"Message number {next(count)}"))
        app.send(clear=True, line={"user": "Sam", "platform": "kick", "parts": [{"e": "Move", "u": "https://t/move"}],
                                   "files": {"https://t/move": str(moving)}})
        pump(.3)
        cost("a moving emote", app, 5)
        app.send(clear=True)
        until("the window stayed", lambda: not visible(chat))
        picture(out, "closed", chat, scale, opts)
        save_pictures()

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
        print("The chat passed. By hand: a second screen with another scale, unplugging it, sleep, and a real game.")
    finally:
        app.close()


class Entry(c.Structure):
    _fields_ = [("size", w.DWORD), ("usage", w.DWORD), ("pid", w.DWORD), ("heap", c.c_size_t), ("module", w.DWORD),
                ("threads", w.DWORD), ("parent", w.DWORD), ("priority", c.c_long), ("flags", w.DWORD),
                ("name", c.c_wchar * 260)]


def family(pid):
    """The process and all it started, with their names."""
    listing = snapshot(2, 0)
    entry, found, parents = Entry(size=c.sizeof(Entry)), {}, {}
    more = kernel.Process32FirstW(handle(listing), c.byref(entry))
    while more:
        found[entry.pid] = entry.name
        parents.setdefault(entry.parent, []).append(entry.pid)
        more = kernel.Process32NextW(handle(listing), c.byref(entry))
    closed(listing)
    ours, new = {}, [pid]
    while new:
        one = new.pop()
        if one in found and one not in ours:
            ours[one] = found[one]
            new += parents.get(one, [])
    return ours


def used(pid):
    """Processor seconds and own memory in MB."""
    process = opened(0x1000 | 0x10, False, pid) or opened(0x1000, False, pid)
    if not process:
        return 0, 0
    t = [c.c_uint64() for _ in range(4)]
    times(process, *map(c.byref, t))
    # PROCESS_MEMORY_COUNTERS_EX, whose last field is what only this process has.
    info = (c.c_size_t * 10)()
    size = c.sizeof(info)
    c.cast(info, c.POINTER(w.DWORD))[0] = size
    memory(process, c.byref(info), size)
    closed(process)
    return (t[2].value + t[3].value) / 1e7, info[9] / 2**20


def cost(what, app, seconds, each=lambda: None):
    before = {pid: used(pid)[0] for pid in family(app.app.pid)}
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        each()
        pump(.05)
    names = family(app.app.pid)
    now = {pid: used(pid) for pid in names}
    shares = {pid: 100 * (now[pid][0] - before.get(pid, 0)) / seconds for pid in now}
    parts = ", ".join(f"{names[pid]} {share:.2f}" for pid, share in shares.items() if share)
    print(f"cost: {what}: {sum(shares.values()):.2f}% of a core, {sum(m for _, m in now.values()):.0f} MB"
          f" in {len(now)} processes ({parts or 'nothing'})", flush=True)
    return sum(shares.values())


class Strip:
    """One row of the screen, read quickly."""

    def __init__(self, width):
        self.width, self.screen = width, getdc(None)
        self.dc = compatible(self.screen)
        self.data = handle()
        header = c.create_string_buffer(struct.pack("<IiiHH6I", 40, width, -1, 1, 32, 0, 0, 0, 0, 0, 0))
        self.bitmap = dib(self.screen, header, 0, c.byref(self.data), None, 0)
        self.old = select(self.dc, self.bitmap)

    def edges(self, y):
        """Where the row stops being white, from the left and from the right."""
        blit(self.dc, 0, 0, self.width, 1, self.screen, 0, y, 0xCC0020)
        gdi.GdiFlush()
        row = c.string_at(self.data, self.width * 4)
        dark = [x for x in range(self.width) if row[x * 4 + 1] < 128]
        return (dark[0], dark[-1]) if dark else None

    def close(self):
        select(self.dc, self.old)
        delete(self.bitmap)
        delete_dc(self.dc)
        release(None, self.screen)


def trail(what, start, scale, side, rows, step=None, ours=()):
    """Drags for a second at the pace of the screen. How far the edge on the screen is from where the mouse holds it.

    `step` moves a window itself, which is the best any window can do. `rows` has the row of the bar and, for a page, one
    of the page, which have to stay together."""
    strip = Strip(round(720 * scale))
    behind, apart = [], []
    try:
        assert user.SetCursorPos(start.x, start.y)
        pump(.1)
        first = strip.edges(rows[0])
        assert first, "the window has no dark edge there"
        if step is None:
            press(True)
        for i in range(1, 61):
            x = start.x + round((i if i <= 30 else 60 - i) * 5 * scale)
            assert user.SetCursorPos(x, start.y)
            if step:
                step(x - start.x)
            else:
                pump(0)
            flush()
            found = strip.edges(rows[0])
            assert found and (ours == () or top(w.POINT(x, start.y)) in (game, *ours)), "another window is there"
            behind.append(abs(found[side] - first[side] - (x - start.x)) / scale)
            for row in rows[1:]:
                other = strip.edges(row)
                apart.append(abs(other[side] - found[side]) / scale if other else 999)
    finally:
        if step is None:
            press(False)
        strip.close()
    print(f"drag: {what}: {median(behind):.1f} points behind the mouse in the middle, {max(behind):.1f} at worst"
          + (f", bar and page {median(apart):.1f} apart, {max(apart):.1f} at worst" if apart else ""), flush=True)
    pump(.2)
    return median(behind)


def ideal(scale):
    """A black window of this script, moved in the same step as the mouse."""
    x, y, wide, high = [round(n * scale) for n in (32, 32, 400, 300)]
    plain = window(0x08000088, "STATIC", "Streamerz test ideal", 0x80000004, x, y, wide, high, None, None, None, None)
    show(plain, 4)
    pump(.2)
    try:
        return trail("ideal", w.POINT(x + wide // 2, y + 10), scale, 0, [y + 5],
                     lambda by: place(plain, None, x + by, y, 0, 0, 0x15))
    finally:
        destroy(plain)
        pump(.1)


# What happens in the page is said in its colours, which is all this test can see of it.
PAGE = """<!doctype html><style>html,body{background:white}body{margin:0;height:2000px;font:20px sans-serif}div,input{position:fixed}
#a,#c{top:20px;width:80px;height:60px}#a{left:20px;background:#f00}#c{left:200px;background:#00f}
#b{left:20px;top:100px;width:120px;font-size:20px}#e{left:200px;top:100px;width:40px;height:24px;background:#f00}
@media(prefers-color-scheme:dark){#e{background:#0f0}}#d{left:0;right:0;top:150px;height:20px;background:#222}
#custom{left:270px;top:100px;width:40px;height:24px;background:red}</style><div id=custom class="chat-line__message"></div>
<div id=a></div><input id=b><div id=c></div><div id=e></div><div id=d></div>
<script>a.onclick=()=>a.style.background=a.style.background?'#ff0':'#0f0';
b.oninput=()=>{if(b.value=='rose')c.style.background='#ff0'};
onscroll=()=>c.style.background='#f0f'</script>"""
MOVING_PAGE = """<!doctype html><style>div{position:fixed;left:20px;top:80px;background:#6d28d9;color:#fff;padding:20px;
font:700 40px sans-serif;animation:a 2s linear infinite alternate}@keyframes a{to{transform:translateX(180px)}}</style>
<div>Rose</div>"""


def web(binary, env, folder, out):
    scale = user.GetDpiForSystem() / 96
    # In the page, from its corner under the bar.
    on = lambda x, y: w.POINT(round((32 + x) * scale), round((32 + 34 + y) * scale))
    red, green, blue, yellow, pink = 0x0000FF, 0x00FF00, 0xFF0000, 0x00FFFF, 0xFF00FF
    left, middle, field, empty = on(30, 30), on(240, 50), on(60, 112), on(340, 60)
    page = Path(folder) / "page.html"
    page.write_text(PAGE)
    # A white page would look see-through over the white scene: a dark square under it tells.
    mark = window(0, "STATIC", "", 0x50000004, empty.x - 10, empty.y - 10, 20, 20, game, None, None, None)
    assert mark
    pump(.3)
    dark = sample(empty)
    assert dark & 255 < 128, f"no square: {dark:06x}"
    app = Surface(binary, env)
    opts = dict(content="web", locked=False, x=32, y=32, width=400, height=300, excludeCapture=False)
    shows = dict(url=page.as_uri(), zoom=100, transparent=True, muted=True, opacity=100, reloadSeconds=0,
                 chat="twitch", css="#custom{background:lime}", script="")

    def send(**changes):
        opts.update(changes)
        app.send(settings=opts, page=shows, title="Page", lockLabel="Lock", hint="Lock it and clicks go to the game")

    def until(what, check, seconds=5):
        end = time.monotonic() + seconds
        while not check():
            assert app.app.poll() is None, f"it ended: {what}, {app.events}"
            if time.monotonic() > end:
                picture(out, "web-failed", chat, scale, opts, also)
                save_pictures()
                seen = " ".join(f"{sample(point):06x}" for point in (left, middle, empty))
                raise AssertionError(f"{what}: {seen} {app.events}")
            pump(.03)

    chat = also = None
    try:
        send()
        end = time.monotonic() + 20
        while not any("page" in e or "unavailable" in e for e in app.events) and time.monotonic() < end:
            pump(.05)
        if {"unavailable": "engine"} in app.events:
            raise RuntimeError("This Windows has no WebView2. Install it and run the check again.")
        assert {"page": "ready"} in app.events, app.events
        chat, also = find("Streamerz Chat", None), find("Streamerz Page", None)
        assert chat and also, "a window is missing"
        for one in (chat, also):
            pid = w.DWORD()
            owner(one, c.byref(pid))
            assert pid.value == app.app.pid, "another floating window is open: close it first"
        until("the page isn't on the screen", lambda: sample(left) == red)
        until("the page isn't see-through", lambda: sample(empty) == dark)
        until("the page isn't told that dark is preferred", lambda: sample(on(220, 112)) == green)
        until("custom CSS lost to the chat style", lambda: sample(on(280, 112)) == green)
        shows["transparent"] = False
        send()
        until("the page stayed see-through", lambda: sample(empty) == 0xFFFFFF)
        picture(out, "web-opaque", chat, scale, opts, also)
        shows["transparent"] = True
        send()
        until("the page stayed opaque", lambda: sample(empty) == dark)
        user.DestroyWindow(w.HWND(mark))
        until("the page keeps what was behind it", lambda: sample(empty) == 0xFFFFFF)
        picture(out, "web-open", chat, scale, opts, also)
        print("passed: shows a page, see-through", flush=True)

        click_page(left, also)
        until("the click did not reach the page", lambda: sample(left) == green)
        click_page(field, also)
        pump(.3)
        assert ancestor(foreground(), 2) == also, "the page did not get the keyboard"
        for key in b"ROSE":
            user.keybd_event(key, 0, 0, 0)
            user.keybd_event(key, 0, 2, 0)
            pump(.03)
        until("the keys did not reach the page", lambda: sample(middle) == yellow)
        picture(out, "web-typed", chat, scale, opts, also)
        user.mouse_event(0x800, 0, 0, w.DWORD(-360 & 0xFFFFFFFF), 0)
        until("the wheel did not reach the page", lambda: sample(middle) == pink)
        print("passed: clicks, keys and the wheel reach the page", flush=True)
        save_pictures()

        trail("a page, moved", on(120, -17), scale, 0, [on(0, -8).y, on(0, 160).y], ours=(chat, also))
        send(**{k: moves(app)[-1][k] for k in ("x", "y", "width", "height")} if moves(app) else {})
        pump(.2)
        assert tuple(opts[k] for k in ("x", "y")) == (32, 32), f"it did not come back with the mouse: {opts}"

        send(locked=True)
        # Both ends of the box, which is 60 high: where it was before.
        until("the page is gone or moved once locked", lambda: sample(on(30, 23)) == sample(on(30, 77)) == green)
        # Below its arrow and its handle, and on both.
        side = [on(393, y) for y in (8, 60, 240)]
        until("the scroll bar stays over the game", lambda: all(sample(p) == 0xFFFFFF for p in side))
        picture(out, "web-locked", chat, scale, opts, also)
        assert top(left) == game, "the locked page takes the mouse"
        clicks.clear()
        press_at(left)
        assert clicks == [game] and sample(left) == green, "a click reached the locked page"
        assert foreground() == game
        print("passed: locked, clicks and keys go to the game", flush=True)
        pump(5)  # The scroll bar fades away first.
        still = cost("a still page", app, 5)
        page.write_text(MOVING_PAGE)
        app.send(settings=opts, page=dict(shows, url=page.as_uri() + "?moving", css="#none{}"), title="Page")
        pump(3)
        cost("a moving page", app, 5)
        picture(out, "web-moving", chat, scale, opts, also)
        save_pictures()
        assert still < 1, "a still page costs something"
    finally:
        started = [pid for pid in family(app.app.pid)]
        app.close()
        end = time.monotonic() + 5
        while time.monotonic() < end and any(family(pid) for pid in started):
            pump(.1)
        left_over = [name for pid in started for name in family(pid).values()]
        assert not left_over, f"still running: {left_over}"
        print("passed: its processes end with it", flush=True)


def chats(binary, env, folder, out):
    """Pages that paint a backdrop of their own, over a dark field. The mouse is only used to scare the preview away."""
    scale = user.GetDpiForSystem() / 96
    size = lambda n: round(n * scale)
    # Light text on white would tell nothing: it is dark behind the page.
    behind = window(0, "STATIC", "", 0x50000004, 0, 0, size(480), size(660), game, None, None, None)
    assert behind
    pump(.3)
    dark = sample(w.POINT(size(200), size(300)))
    assert max(dark & 255, dark >> 8 & 255, dark >> 16) < 128, f"no dark field: {dark:06x}"
    empty = (dark & 255, dark >> 8 & 255, dark >> 16)
    app = Surface(binary, env)
    opts = dict(content="web", locked=False, x=32, y=32, width=WIDE, height=HIGH + 34, excludeCapture=False)
    shows = dict(zoom=100, transparent=True, muted=True, onlyMessages=True, css="", script="", opacity=100)
    bad = []

    def send(more={}, **changes):
        opts.update(changes)
        app.send(settings=opts, page=shows, title="Chat", lockLabel="Lock", hint="", **more)

    def part(x, y, wide, high):
        wide, high = size(wide), size(high)
        raw = grab(size(32 + x), size(32 + 34 + y), wide, high)
        seen = [(raw[i + 2], raw[i + 1], raw[i]) for i in range(0, len(raw), 4)]
        return [None if one == empty else one for one in seen]

    def ready(times):
        end = time.monotonic() + 20
        while sum(e.get("page") == "ready" for e in app.events) < times:
            assert app.app.poll() is None and time.monotonic() < end, f"the page did not load: {app.events}"
            pump(.05)

    def see(name, chat):
        end = time.monotonic() + 4
        while True:
            wrong = judge(lambda x, y: part(x, y, 1, 1)[0], part, chat, opts["locked"], shows["onlyMessages"])
            if not wrong or time.monotonic() > end:
                picture(out, name, find("Streamerz Chat", None), scale, opts, find("Streamerz Page", None))
                return bad.extend(f"{name}: {one}" for one in wrong)
            pump(.2)

    try:
        for turn, (chat, (body, _)) in enumerate(CHATS.items(), 1):
            page = Path(folder) / f"{chat}.html"
            page.write_text(body)
            shows.update(url=page.as_uri(), chat=chat)
            send(locked=False)
            if turn == 1:
                pump(1)
                if {"unavailable": "engine"} in app.events:
                    raise RuntimeError("This Windows has no WebView2. Install it and run the check again.")
            ready(turn)
            pump(1.2)  # It made itself again by now.
            see(f"{chat}-open", chat)
            send(locked=True)
            see(f"{chat}-locked", chat)
            shows["onlyMessages"] = False
            send()
            see(f"{chat}-all", chat)
            shows["onlyMessages"] = True
            save_pictures()
        assert not bad, "\n".join(bad)
        print("passed: the chats of Twitch, YouTube and Kick are see-through, also after they change", flush=True)

        page.with_name("media.html").write_text(MEDIA)
        shows.update(url=page.with_name("media.html").as_uri(), chat="", transparent=False)
        send(locked=False)
        ready(len(CHATS) + 1)
        end = time.monotonic() + 6
        while part(150, 130, 1, 1) != [(0, 255, 0)]:
            assert time.monotonic() < end, f"a page with sound stopped: {part(150, 130, 1, 1)}"
            pump(.1)
        print("passed: a page with sound and video runs", flush=True)

        # The form is open, which is 560 wide in the middle. The mouse goes to the window, and it goes to the other side.
        wide = user.GetSystemMetrics(0)
        shows.update(url=page.as_uri(), chat="kick", transparent=True)
        send(dict(editing=True))
        ready(len(CHATS) + 2)
        pump(.5)
        chat, bounds = find("Streamerz Chat", None), w.RECT()

        def place_now():
            rect(chat, c.byref(bounds))
            return bounds.left, bounds.right
        first = place_now()
        assert first[0] < size(20) and first[1] <= (wide - size(560)) // 2, f"the preview is over the form: {first}"
        assert user.SetCursorPos((first[0] + first[1]) // 2, size(200))
        end = time.monotonic() + 3
        while place_now()[0] < (wide + size(560)) // 2:
            assert time.monotonic() < end, f"the preview stays under the mouse: {place_now()}"
            pump(.05)
        assert foreground() == game, "the preview took the keyboard"
        user.SetCursorPos(wide // 2, user.GetSystemMetrics(1) // 2)
        send(dict(editing=False))
        end = time.monotonic() + 3
        while abs(place_now()[0] - size(32)) > 2:
            assert time.monotonic() < end, f"it did not come back: {place_now()}"
            pump(.05)
        print("passed: the preview stays clear of the form and of the mouse", flush=True)
    finally:
        save_pictures()
        app.close()
        destroy(behind)


def click_page(point, page):
    """The page takes the keyboard with a click, as any window does."""
    assert user.SetCursorPos(point.x, point.y)
    pump(.08)
    assert top(point) == page and ancestor(foreground(), 2) in (game, page), "another window is there"
    press(True)
    press(False)
    pump(.1)


def press_at(point):
    assert user.SetCursorPos(point.x, point.y)
    pump(.08)
    assert top(point) == game, "another window is there"
    press(True)
    press(False)
    pump(.2)


def moves(app):
    return [e["move"] for e in app.events if "move" in e]


class Both:
    """What is said, on the screen and in the result."""

    def __init__(self, file):
        self.file, self.screen = file, sys.stdout

    def write(self, text):
        self.file.write(text)
        self.file.flush()
        return self.screen.write(text)

    def flush(self):
        self.screen.flush()


def on_screen(args, parts):
    """The checks that need the screen, over a white window of its own."""
    global game, original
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
        assert foreground() == game, "Windows kept another window in front"
        # The browser lets go of its files a little after it ends.
        with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as folder:
            env = dict(os.environ, HOME=folder, USERPROFILE=folder, APPDATA=folder, LOCALAPPDATA=folder,
                       TEMP=folder, TMP=folder,
                       XDG_CONFIG_HOME=folder, XDG_CACHE_HOME=folder, XDG_RUNTIME_DIR=folder,
                       XDG_DATA_HOME=folder, XDG_STATE_HOME=folder)
            env.pop("STREAMERZ_CONFIG", None)
            ideal(user.GetDpiForSystem() / 96)
            for part in parts:
                focus(game)
                clicks.clear()
                attempt(part.__name__, lambda: part(args.binary.resolve(), env, folder, args.out))
    finally:
        destroy(game)
        user.SetCursorPos(saved.x, saved.y)


failed, captures = [], []


def refused(command):
    """Windows doesn't take the first three pictures: the window stays, tries again and says so once each way."""
    env = dict(os.environ, STREAMERZ_FAIL_AT="show:3")
    app = sp.Popen([*command, "--floating-chat"], stdin=sp.PIPE, stdout=sp.PIPE, env=env, encoding="utf-8")
    try:
        first = {"settings": {"content": "chat", "locked": False, "width": 400, "height": 480}, "turn": 0, "title": "Chat"}
        app.stdin.write(json.dumps(first) + "\n")
        app.stdin.flush()
        time.sleep(7)
        assert app.poll() is None, "it ended"
        said = [json.loads(line) for line in app.communicate(timeout=10)[0].splitlines()]
        notes = [line["note"] for line in said if "note" in line]
        assert len(notes) == 2 and "didn't take" in notes[0] and "again" in notes[1], notes
        print("refused three times: stays, and is back by itself", flush=True)
    finally:
        app.kill()


def attempt(name, check):
    """One part that fails says so and lets the others run."""
    try:
        check()
    except Exception:
        failed.append(name)
        print(f"FAILED: {name}\n{traceback.format_exc()}", flush=True)


def in_app(args):
    script = Path(__file__).resolve().with_name("windows-floating-app.py")
    run = sp.run([sys.executable, "-X", "utf8", str(script), str(args.app.resolve()), "--out", str(args.out or "pictures")],
                 stdout=sp.PIPE, stderr=sp.STDOUT, encoding="utf-8", errors="replace", timeout=360)
    print(run.stdout, flush=True)
    assert run.returncode == 0, "see above"


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("binary", type=Path)
    parser.add_argument("--app", type=Path, help="Streamerz.exe with dev-ui, to make windows in it too")
    parser.add_argument("--out", type=Path)
    parser.add_argument("--only", choices=["chat", "web", "chats", "app"])
    args = parser.parse_args()
    if args.only == "app" and not args.app:
        parser.error("--only app needs --app Streamerz.exe")
    result = None
    if args.out:
        args.out.mkdir(parents=True, exist_ok=True)
        result = (args.out / "result.txt").open("w", encoding="utf-8")
        sys.stdout = Both(result)
    user.SetProcessDpiAwarenessContext(c.c_void_p(-4))
    parts = [part for name, part in (("chat", test), ("web", web), ("chats", chats)) if args.only in (None, name)]
    if parts:
        attempt("screen", lambda: on_screen(args, parts))
    if args.only in (None, "chat"):
        attempt("refused", lambda: refused([str(args.binary.resolve())]))
    if args.app and args.only in (None, "app"):
        attempt("app", lambda: in_app(args))
    print("FAILED: " + ", ".join(failed) if failed else "Everything passed")
    print("Done")
    sys.exit(bool(failed))

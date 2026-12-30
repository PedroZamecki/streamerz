#!/usr/bin/env python3
"""Presses real keys on Windows and checks that each shortcut runs its action once. About 40 seconds.

    python -X utf8 dev/windows-shortcuts.py Streamerz.exe [--print-screen]

Nobody may be typing meanwhile: the keys go to a small window of this script, and it stops when another one comes to the
front. Streamerz runs hidden with settings of its own in a temporary folder: use a release build with STREAMERZ_VERSION
set, any other opens its window over this one. `--print-screen` also presses that key, last, which may open Windows'
screen capture (Esc closes it).
"""
import ctypes as c
import ctypes.wintypes as w
import json
import os
import shutil
import socket
import subprocess
import sys
import threading
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import harness

user, kernel = c.WinDLL("user32", use_last_error=True), c.WinDLL("kernel32", use_last_error=True)
PROC = c.WINFUNCTYPE(c.c_ssize_t, w.HWND, w.UINT, w.WPARAM, w.LPARAM)
CTRL, ALT, SHIFT = 2, 8, 1  # as Streamerz writes them
GAME, QUIT = 0x8001, 0x0012


class Class(c.Structure):
    _fields_ = [("style", w.UINT), ("proc", PROC), ("a", c.c_int), ("b", c.c_int), ("instance", w.HINSTANCE), ("icon", w.HANDLE),
                ("cursor", w.HANDLE), ("back", w.HANDLE), ("menu", w.LPCWSTR), ("name", w.LPCWSTR)]


class Device(c.Structure):
    _fields_ = [("page", w.USHORT), ("usage", w.USHORT), ("flags", w.DWORD), ("window", w.HWND)]


class Key(c.Structure):
    _fields_ = [("vk", w.WORD), ("scan", w.WORD), ("flags", w.DWORD), ("time", w.DWORD), ("extra", c.c_size_t)]


class Mouse(c.Structure):
    _fields_ = [("dx", w.LONG), ("dy", w.LONG), ("data", w.DWORD), ("flags", w.DWORD), ("time", w.DWORD), ("extra", c.c_size_t)]


class Either(c.Union):
    _fields_ = [("key", Key), ("mouse", Mouse)]


class Input(c.Structure):
    _fields_ = [("type", w.DWORD), ("is_", Either)]


user.DefWindowProcW.argtypes, user.DefWindowProcW.restype = [w.HWND, w.UINT, w.WPARAM, w.LPARAM], c.c_ssize_t
user.CreateWindowExW.restype, user.GetForegroundWindow.restype = w.HWND, w.HWND
user.CreateWindowExW.argtypes = [w.DWORD, w.LPCWSTR, w.LPCWSTR, w.DWORD] + [c.c_int] * 4 + [w.HWND, w.HMENU, w.HINSTANCE, w.LPVOID]
user.PostMessageW.argtypes = [w.HWND, w.UINT, w.WPARAM, w.LPARAM]
kernel.GetModuleHandleW.restype, kernel.GetModuleHandleW.argtypes = w.HINSTANCE, [w.LPCWSTR]

# Each shortcut's name, key and modifiers in Streamerz.
SHORTCUTS = {"Ctrl+Shift+F9": (120, CTRL | SHIFT), "Ctrl+Alt+F9": (120, CTRL | ALT), "F12": (123, 0), "Num 7": (103, 0),
             "Shift+Num 7": (103, SHIFT), "Ctrl+Enter": (10, CTRL), "Ctrl+Num Enter": (125, CTRL), "Ctrl+Pause": (19, CTRL)}
PLACE = {"ctrl": 0x1D, "alt": 0x38, "shift": 0x2A}


def send(scan, up=False, extended=False):
    event = Input(1)
    event.is_.key = Key(0, scan, 8 | (2 if up else 0) | (1 if extended else 0), 0, 0)
    user.SendInput(1, c.byref(event), c.sizeof(Input))
    time.sleep(.03)


def press(scan, *held, extended=False, modifiers_first=False, repeats=0):
    for name in held:
        send(PLACE[name])
    for _ in range(repeats + 1):
        send(scan, extended=extended)
    letting_go = [(PLACE[name], False) for name in reversed(held)]
    letting_go.insert(len(held) if modifiers_first else 0, (scan, extended))
    for key, is_extended in letting_go:
        send(key, True, is_extended)


def hold():
    """The other program: it takes Ctrl+Alt+F9 until its input closes."""
    print(user.RegisterHotKey(None, 1, 1 | 2, 0x78), flush=True)
    sys.stdin.read()


def num_lock():
    # A new process sees the keyboard as it is now.
    look = "import ctypes;print(ctypes.windll.user32.GetKeyState(0x90)&1)"
    return subprocess.run([sys.executable, "-c", look], capture_output=True, text=True).stdout.strip() == "1"


def window(ready):
    """The window in front that gets the keys."""
    def told(handle, message, wide, long):
        if message == GAME:  # As a game that reads the keyboard itself and turns shortcuts off.
            device = Device(1, 6, 0x200 if wide else 1, handle if wide else None)
            user.RegisterRawInputDevices(c.byref(device), 1, c.sizeof(Device))
        return user.DefWindowProcW(handle, message, wide, long)
    keep, instance = PROC(told), kernel.GetModuleHandleW(None)
    user.RegisterClassW(c.byref(Class(0, keep, 0, 0, instance, None, None, 6, None, "shortcuts")))
    handle = user.CreateWindowExW(8, "shortcuts", "Streamerz shortcut test, please don't type", 0x10CF0000, 100, 100, 480, 160, None, None, instance, None)
    user.SetForegroundWindow(handle)
    ready.append(handle)
    message = w.MSG()
    while user.GetMessageW(c.byref(message), None, 0, 0) > 0:
        user.TranslateMessage(c.byref(message))
        user.DispatchMessageW(c.byref(message))


def main():
    if sys.argv[1:] == ["hold"]:
        return hold()
    exe = Path(sys.argv[1]).resolve()
    shortcuts = dict(SHORTCUTS)
    if "--print-screen" in sys.argv:
        shortcuts["Print Screen"] = (154, 0)
    with socket.socket() as probe:
        probe.bind(("127.0.0.1", 0))
        port = probe.getsockname()[1]
    failed = 0
    other = subprocess.Popen([sys.executable, __file__, "hold"], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)
    print("another program took Ctrl+Alt+F9:", other.stdout.readline().strip() == "1")
    with harness.scratch("streamerz-shortcuts-") as folder:
        home = Path(folder) / "streamerz"
        home.mkdir()
        actions = [{"id": f"a{n}", "name": name, "enabled": True, "group": "", "queue": "00000000-0000-0000-0000-000000000000",
                    "triggers": [{"id": f"t{n}", "type": 16001, "enabled": True, "keyCode": code, "modifierMask": mask}],
                    "subActions": [{"id": f"s{n}", "type": 1020, "logLevel": 1, "message": f"ran <{name}>"}]}
                   for n, (name, (code, mask)) in enumerate(shortcuts.items())]
        (home / "streamerz.json").write_text(json.dumps({
            "start_hidden": True, "locale": "en_US", "updates": "ignore", "setup_completed": True, "instance_name": "shortcuts",
            "websockets": {"port": port}, "actions": {"actions": actions}}))
        env = dict(os.environ, APPDATA=folder, LOCALAPPDATA=folder, STREAMERZ_DEV="1", STREAMERZ_DEV_PORT=str(port))
        program = shutil.copy2(exe, Path(folder) / "Streamerz.exe")
        app = subprocess.Popen([str(program), "--config", str(home / "streamerz.json")], env=env,
                               stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        log = home / "logs/latest.log"
        try:
            for _ in range(200):
                with socket.socket() as probe:
                    if probe.connect_ex(("127.0.0.1", port)) == 0:
                        break
                time.sleep(.1)
            time.sleep(2)
            if not log.is_file():
                sys.exit("No log in its folder: this is a dev build, make a release one with STREAMERZ_VERSION set.")
            ready = []
            threading.Thread(target=window, args=(ready,), daemon=True).start()
            time.sleep(1)
            front = ready[0]

            def in_front():
                if user.GetForegroundWindow() != front:
                    sys.exit("Another window came to the front: stopped, no more keys were sent.")

            def check(what, name, *keys, times=1, then=None, **how):
                nonlocal failed
                in_front()
                before = len(log.read_text(encoding="utf-8", errors="replace"))
                press(*keys, **how)
                time.sleep(.5)
                if then:
                    then()
                new = log.read_text(encoding="utf-8", errors="replace")[before:]
                ran = [line.split("ran <")[1].split(">")[0] for line in new.splitlines() if "ran <" in line]
                good = ran == [name] * times
                failed += not good
                print(f"{'ok  ' if good else 'FAIL'} {what}: {', '.join(ran) or 'nothing ran'}", flush=True)

            check("a free one", "Ctrl+Shift+F9", 0x43, "ctrl", "shift")
            check("held down", "Ctrl+Shift+F9", 0x43, "ctrl", "shift", repeats=15)
            check("one another program took", "Ctrl+Alt+F9", 0x43, "ctrl", "alt")
            check("the same, modifiers let go of first", "Ctrl+Alt+F9", 0x43, "ctrl", "alt", modifiers_first=True)
            check("F12", "F12", 0x58)
            check("Enter", "Ctrl+Enter", 0x1C, "ctrl")
            check("the keypad's Enter", "Ctrl+Num Enter", 0x1C, "ctrl", extended=True)
            check("Ctrl+Pause", "Ctrl+Pause", 0x46, "ctrl", extended=True)
            first = num_lock()
            for _ in range(2):
                state = "on" if num_lock() else "off"
                check(f"keypad, Num Lock {state}", "Num 7", 0x47)
                check(f"keypad with Shift, Num Lock {state}", "Shift+Num 7", 0x47, "shift")
                check(f"Home isn't the keypad's 7, Num Lock {state}", "", 0x47, extended=True, times=0)
                in_front()
                press(0x45)
                time.sleep(.2)
            if num_lock() != first:
                in_front()
                press(0x45)
            user.PostMessageW(front, GAME, 1, 0)
            time.sleep(.3)
            check("over a game that turns shortcuts off", "Ctrl+Shift+F9", 0x43, "ctrl", "shift")
            check("the same with F12", "F12", 0x58)
            user.PostMessageW(front, GAME, 0, 0)
            if "Print Screen" in shortcuts:
                check("Print Screen", "Print Screen", 0x37, extended=True, then=lambda: (time.sleep(1), press(0x01)))
            print("\n".join(line for line in log.read_text(encoding="utf-8", errors="replace").splitlines() if "Hotkeys" in line and "pressed" not in line))
            user.PostMessageW(front, QUIT, 0, 0)
        finally:
            other.stdin.close()
            if app.poll() is None:
                app.terminate()
                app.wait(timeout=15)
    print("FAILED:" if failed else "every shortcut ran once", failed or "")
    return bool(failed)


if __name__ == "__main__":
    sys.exit(main())

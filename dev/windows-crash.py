#!/usr/bin/env python3
"""dev/crash.py for Windows itself: crashes a release build on purpose and checks that it comes back. About a minute.

    python -X utf8 dev/windows-crash.py Streamerz.exe

It runs hidden, with settings of its own in a temporary folder and a pretend OBS. A crash is a bad memory access inside
the program, as a fault of a driver would be. After three in ten minutes it must stay closed, and so must one that was
asked to quit. The build needs STREAMERZ_VERSION set: a dev build never starts itself again.
"""
import ctypes
import json
import os
import shutil
import subprocess
import sys
import tempfile
import time
from ctypes import wintypes
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import harness


def powershell(command):
    out = subprocess.run(["powershell", "-NoProfile", "-Command", "$ProgressPreference='SilentlyContinue';" + command],
                         capture_output=True, text=True).stdout.strip()
    found = json.loads(out) if out else []
    return found if isinstance(found, list) else [found]


def running(binary):
    """The pid and the command line of the Streamerz of this folder, not its window."""
    for row in powershell("Get-CimInstance Win32_Process -Filter \"Name='Streamerz.exe'\" | "
                          "Select-Object ProcessId,ExecutablePath,CommandLine | ConvertTo-Json -Compress"):
        if os.path.normcase(row["ExecutablePath"] or "") == os.path.normcase(str(binary)) and "--frontend" not in (row["CommandLine"] or ""):
            return row["ProcessId"], row["CommandLine"]
    return None, ""


def linked(pid, port):
    return bool(powershell(f"Get-NetTCPConnection -OwningProcess {pid} -RemotePort {port} -State Established "
                           "-ErrorAction SilentlyContinue | Select-Object RemotePort | ConvertTo-Json -Compress"))


def until(what, check, seconds=30):
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        if found := check():
            return found
        time.sleep(.1)
    raise RuntimeError(f"FAILED: {what}")


def fault(pid):
    """Starts a thread in the program at an address that holds nothing."""
    kernel = ctypes.WinDLL("kernel32", use_last_error=True)
    kernel.OpenProcess.restype = kernel.CreateRemoteThread.restype = wintypes.HANDLE
    process = wintypes.HANDLE(kernel.OpenProcess(0x43A, False, pid))
    if not process or not kernel.CreateRemoteThread(process, None, ctypes.c_size_t(0), ctypes.c_void_p(0x10), None, 0, None):
        raise ctypes.WinError(ctypes.get_last_error())
    kernel.CloseHandle(process)


def free_port():
    import socket
    with socket.socket() as probe:
        probe.bind(("127.0.0.1", 0))
        return probe.getsockname()[1]


def main():
    with tempfile.TemporaryDirectory(prefix="streamerz-crash-", ignore_cleanup_errors=True) as folder:
        folder = os.path.realpath(folder)
        binary = Path(shutil.copy2(sys.argv[1], Path(folder) / "Streamerz.exe"))
        home = Path(folder) / "streamerz"
        home.mkdir()
        port, obs = free_port(), free_port()
        harness.PORT = port
        (home / "streamerz.json").write_text(json.dumps({
            "setup_completed": True, "updates": "ignore", "websockets": {"port": port},
            "obs": {"connections": [{
                "id": "c0000000-0000-4000-8000-000000000001", "name": "Test", "host": "127.0.0.1", "port": obs,
                "password": "", "version": 5, "autoConnect": True, "reconnect": True}]}}))
        env = {**os.environ, "APPDATA": folder, "LOCALAPPDATA": folder}
        for key in ("STREAMERZ_CONFIG", "STREAMERZ_DEV"):
            env.pop(key, None)
        quiet = {"stdout": subprocess.DEVNULL, "stderr": subprocess.DEVNULL}
        fake = subprocess.Popen([sys.executable, "-P", str(Path(__file__).with_name("fake_obs.py")), "--port", str(obs)], **quiet)

        def answers():
            try:
                harness.Ws().s.close()
                return True
            except OSError:
                return False

        def ready(pid):
            until("its server answers", answers)
            until("OBS is connected", lambda: linked(pid, obs))

        try:
            pid = subprocess.Popen([str(binary), "--hidden"], env=env, **quiet).pid
            ready(pid)
            time.sleep(12)  # it gives back what starting took after 8
            began, before = time.monotonic(), harness.windows_use(pid)
            time.sleep(10)
            after = harness.windows_use(pid)
            print(f"hidden with OBS: {after[1] / 1024:.1f} MB in memory, {after[2] / 1024:.1f} MB of its own, {100 * (after[0] - before[0]) / (time.monotonic() - began):.2f}% of a core", flush=True)
            for n in range(3):
                began = time.monotonic()
                fault(pid)
                pid, line = until("it comes back", lambda old=pid: (found := running(binary))[0] not in (None, old) and found)
                until("its server answers", answers)
                back = time.monotonic() - began
                ready(pid)
                if "--hidden" not in line or "--after-crash" not in line:
                    raise RuntimeError(f"FAILED: started with {line}")
                print(f"crash {n + 1}: back after {back:.1f} s, with OBS after {time.monotonic() - began:.1f} s", flush=True)
            reports = list(Path(folder).glob("**/logs/crash-*.txt"))
            print(f"{len(reports)} crash reports", flush=True)
            if len(reports) != 3 or not all("Fault 0xc0000005 at 0x10," in report.read_text(encoding="utf-8") for report in reports):
                raise RuntimeError("FAILED: a report doesn't say where it failed")
            fault(pid)
            until("the last one ends", lambda: running(binary)[0] is None)
            time.sleep(4)
            if running(binary)[0]:
                raise RuntimeError("FAILED: it came back a fourth time")
            print("A fourth crash: it stays closed")
        finally:
            fake.terminate()
            if left := running(binary)[0]:
                os.kill(left, 9)
                time.sleep(1)


if __name__ == "__main__":
    main()

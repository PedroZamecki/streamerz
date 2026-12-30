"""Shared helpers for the Smoke and capture scripts: the dev instance's WebSocket client and the
port and instance checks that keep a test from driving an instance that is not its own."""
import base64, contextlib, json, os, re, shutil, socket, struct, tempfile, time
from pathlib import Path

PORT = int(os.environ.get("STREAMERZ_SMOKE_PORT", "8095"))
# A test window never opens on the desktop someone is using: under a Wayland session it goes to the hidden display.
if os.environ.get("WAYLAND_DISPLAY"):
    os.environ["DISPLAY"] = ":99"
env = dict(os.environ, DISPLAY=os.environ.get("DISPLAY", ":99"), STREAMERZ_DEV="1", STREAMERZ_DEV_PORT=str(PORT))
env.pop("WAYLAND_DISPLAY", None)


@contextlib.contextmanager
def scratch(prefix):
    """A temporary folder that is really gone afterwards. Windows keeps a program's file for a moment after it ends, and
    a folder left behind each run holds a copy of the program: 3 GB of them once filled the test computer. Those a
    killed run left are taken along after a day."""
    ours = re.compile(r"streamerz-(chats|cost|crash|dev|engine|face|floating|looks|made|shortcuts|sound|stream|sync|test|ui-source)-")
    for old in Path(tempfile.gettempdir()).glob("streamerz-*"):
        with contextlib.suppress(OSError):
            if ours.match(old.name) and not old.is_symlink() and old.is_dir() and time.time() - old.stat().st_mtime > 86400:
                shutil.rmtree(old, ignore_errors=True)
    folder = tempfile.mkdtemp(prefix=prefix)
    try:
        yield folder
    finally:
        for _ in range(40):
            shutil.rmtree(folder, ignore_errors=True)
            if not os.path.exists(folder):
                break
            time.sleep(.25)
        else:
            print("left behind, still in use:", folder)


class Ws:
    def __init__(self, expected_name=None, path="/", origin="", first=None):
        self.s = socket.create_connection(("127.0.0.1", PORT), timeout=15)
        try:
            key = base64.b64encode(os.urandom(16)).decode()
            origin = origin and f"Origin: {origin}\r\n"
            self.s.sendall(f"GET {path} HTTP/1.1\r\nHost: x\r\n{origin}Upgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: {key}\r\nSec-WebSocket-Version: 13\r\n\r\n".encode())
            headers = bytearray()
            while not headers.endswith(b"\r\n\r\n"):
                if len(headers) == 16_384:
                    raise ConnectionError("WebSocket handshake headers are too large")
                headers.extend(self._read_exactly(1))
            if headers.split(b"\r\n", 1)[0].split()[1:2] != [b"101"]:
                raise ConnectionError("WebSocket upgrade was refused")
            if first is not None:
                self.send(first)
            self.hello = self.read()
            if expected_name is not None:
                verify_instance(self.hello, expected_name)
        except BaseException:
            self.s.close()
            raise

    def _read_exactly(self, size):
        data = bytearray()
        while len(data) < size:
            part = self.s.recv(min(size - len(data), 65_536))
            if not part:
                raise ConnectionError("WebSocket closed before the response was complete")
            data.extend(part)
        return data

    def read(self):
        h = self._read_exactly(2)
        n = h[1] & 127
        if n == 126:
            n = struct.unpack(">H", self._read_exactly(2))[0]
        elif n == 127:
            n = struct.unpack(">Q", self._read_exactly(8))[0]
        return json.loads(self._read_exactly(n))

    def send(self, req):
        data = json.dumps(req).encode()
        mask = os.urandom(4)
        size = len(data)
        if size < 126:
            hdr = bytes([0x81, 0x80 | size])
        elif size < 65_536:
            hdr = bytes([0x81, 0x80 | 126]) + struct.pack(">H", size)
        else:
            hdr = bytes([0x81, 0x80 | 127]) + struct.pack(">Q", size)
        self.s.sendall(hdr + mask + bytes(b ^ mask[i % 4] for i, b in enumerate(data)))

    def ask(self, req):
        self.send(req)
        return self.read()


def windows_use(pid):
    """A process on Windows: the seconds of processor it took so far, the memory it is in and the memory of its
    own, in KiB. Windows takes the first back from an idle program, so only the second says what it holds."""
    import ctypes
    from ctypes import wintypes

    class Memory(ctypes.Structure):
        _fields_ = [("size", wintypes.DWORD), ("faults", wintypes.DWORD), *((name, ctypes.c_size_t) for name in (
            "peak", "working", "peak_paged", "paged", "peak_nonpaged", "nonpaged", "pagefile", "peak_pagefile"))]

    kernel = ctypes.WinDLL("kernel32", use_last_error=True)
    kernel.OpenProcess.restype = wintypes.HANDLE
    process = wintypes.HANDLE(kernel.OpenProcess(0x1000, False, pid))
    if not process:
        raise ctypes.WinError(ctypes.get_last_error())
    try:
        times, memory = [wintypes.FILETIME() for _ in range(4)], Memory(size=ctypes.sizeof(Memory))
        if not kernel.GetProcessTimes(process, *map(ctypes.byref, times)) or not kernel.K32GetProcessMemoryInfo(
                process, ctypes.byref(memory), memory.size):
            raise ctypes.WinError(ctypes.get_last_error())
        return sum((t.dwHighDateTime << 32) + t.dwLowDateTime for t in times[2:]) / 1e7, memory.working // 1024, memory.pagefile // 1024
    finally:
        kernel.CloseHandle(process)


def require_free_port(port):
    with socket.socket() as probe:
        if os.name != "nt":
            probe.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
        try:
            probe.bind(("127.0.0.1", port))
        except OSError as error:
            raise RuntimeError(f"test port {port} is unavailable; no instance was contacted") from error


def verify_instance(hello, expected_name):
    info = hello.get("info") if isinstance(hello, dict) else None
    if not isinstance(info, dict) or hello.get("request") != "Hello" or info.get("name") != expected_name:
        raise RuntimeError("refusing to drive a WebSocket instance that does not belong to this test")



def free_port():
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]

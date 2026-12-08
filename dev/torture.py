#!/usr/bin/env python3
"""Everything at once: drives a Streamerz build as hard as it can and watches it for leaks.

  python3 -P dev/torture.py BINARY [--minutes 10] [--cycles 4] [--rate 400] [--hidden] [--out DIR]
  python3 -P dev/torture.py --streamerbot [--minutes 3]      (the same server load on the real Streamer.bot)
  python3 -P dev/torture.py BINARY --server-only [...]       (Streamerz under that load alone, to compare)
  python3 -P dev/torture.py BINARY --regulars [...]          (no new viewers: what still grows is a leak)
  ... --no-stall                                             (every subscriber reads: no client stays behind)

Streamerz runs in dev mode (its own isolated settings, port 8097; nothing of the real install is touched).
BINARY is a release build with the dev-ui feature: a debug or fast build forces the window on at start.
The harness enables HTTP before starting the load. Pages are switched with the dev
`page` command, so the press that reads a page ahead isn't part of the page switch timed here.
The load comes in cycles, each a burst of every kind of work followed by a quiet minute; the memory left
after each quiet minute should stay level from cycle to cycle. A leak shows as a slope.

Each burst, all at once:
- chat on the four platforms (InjectChat) at --rate messages a second, from a pool of viewers that keeps
  growing (new names all along, as a raid or a big live does), with commands, long lines, emoji, mixed
  scripts, combining marks, and emotes whose pictures come from a local server (some animated, many
  distinct, so the picture cache fills);
- the automation: 40 chat actions (regex, text, counters, lists, globals, if/else, nested runs), 200
  commands with replies, a blocking queue, timers, custom events;
- the servers: clients subscribed to every event (two that never read), clients that connect, ask and leave,
  DoAction over WebSocket and HTTP with their round trip timed, follows, subs, raids, cheers and TikTok gifts;
- the window (unless --hidden): every page in turn, a few times a second, the chat page for a while under the
  flood, and the window closed and opened again.

Sampled every second: RSS, PSS, anonymous memory, peak, threads, open files and CPU of the program and of its
window process, and the latency of what was asked. Written to --out as samples.json and summary.json.
"""
import base64, http.server, json, os, random, select, shutil, signal, socket, statistics, struct, subprocess, sys
import tempfile, threading, time, urllib.request, zlib

A = sys.argv[1:]


def opt(name, default):
    return type(default)(A[A.index(name) + 1]) if name in A else default


SB = "--streamerbot" in A
MINUTES = opt("--minutes", 3.0 if SB else 10.0)
CYCLES = opt("--cycles", 2 if SB else 4)
RATE = opt("--rate", 400)
HIDDEN = "--hidden" in A
# Only what Streamer.bot can take too: subscribers, clients that come and go, DoAction.
SERVER_ONLY = SB or "--server-only" in A
# Only the 500 regular viewers of each chatter chat: memory that still grows then is a leak, not the
# community growing.
REGULARS = "--regulars" in A
PORT = 8080 if SB else opt("--port", 8097)
HTTP_PORT = 7474 if SB else opt("--http-port", 7497)
IMG_PORT = opt("--images", 8771)
OUT = opt("--out", tempfile.mkdtemp(prefix="streamerz-torture-"))
BIN = None if SB else os.path.abspath(A[0])
os.makedirs(OUT, exist_ok=True)
import multiprocessing

mp = multiprocessing.get_context("fork")  # the workers share this module as it is (no re-import)

# The load comes from several processes (one interpreter alone would measure its own lock, not Streamerz).
stop_all = mp.Event()
burst = mp.Event()
counts = {}
lat = {}
errors = {}
lock = threading.Lock()
outbox = None  # in a worker process: where its numbers go, a second at a time


def count(key, n=1):
    with lock:
        counts[key] = counts.get(key, 0) + n


def took(key, seconds):
    with lock:
        lat.setdefault(key, []).append(seconds * 1000)


def failed(key, why):
    with lock:
        e = errors.setdefault(key, [0, ""])
        e[0] += 1
        e[1] = str(why)[:200]


def flush():
    """Worker side: sends what it counted since the last time and starts over."""
    global counts, lat, errors
    with lock:
        c, l, e = counts, lat, errors
        counts, lat, errors = {}, {}, {}
    if c or l or e:
        outbox.put((c, l, e))


def worker(queue, fn, args):
    global outbox
    outbox = queue
    signal.signal(signal.SIGINT, signal.SIG_IGN)

    def flusher():
        while not stop_all.wait(1.0):
            flush()
        flush()
    threading.Thread(target=flusher, daemon=True).start()
    try:
        fn(*args)
    except Exception as e:  # the run goes on without this worker; its failure is counted
        failed(fn.__name__, repr(e))
    flush()


def collect(queue):
    """Main side: adds up what the workers send."""
    while True:
        item = queue.get()
        if item is None:
            return
        c, l, e = item
        with lock:
            for k, v in c.items():
                counts[k] = counts.get(k, 0) + v
            for k, v in l.items():
                lat.setdefault(k, []).extend(v)
            for k, (n, why) in e.items():
                old = errors.setdefault(k, [0, ""])
                old[0] += n
                old[1] = why


def subscribers(n, readers):
    threads = [threading.Thread(target=subscriber, args=(i < readers,), daemon=True) for i in range(n)]
    for t in threads:
        t.start()
    stop_all.wait()


class Ws:
    """A bare WebSocket client: text frames, answers pings."""

    def __init__(self, port=None, timeout=30):
        self.s = socket.create_connection(("127.0.0.1", port or PORT), timeout=timeout)
        self.s.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
        key = base64.b64encode(os.urandom(16)).decode()
        self.s.sendall(f"GET / HTTP/1.1\r\nHost: 127.0.0.1\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n"
                       f"Sec-WebSocket-Key: {key}\r\nSec-WebSocket-Version: 13\r\n\r\n".encode())
        self.buf = b""
        while b"\r\n\r\n" not in self.buf:
            c = self.s.recv(4096)
            if not c:
                raise EOFError("closed during handshake")
            self.buf += c
        head, self.buf = self.buf.split(b"\r\n\r\n", 1)
        if b" 101 " not in head:
            raise RuntimeError(head[:200])
        self.wlock = threading.Lock()
        self.serial = 0
        if not SB:
            self.read()  # Hello

    def _n(self, n):
        while len(self.buf) < n:
            c = self.s.recv(65536)
            if not c:
                raise EOFError
            self.buf += c
        d, self.buf = self.buf[:n], self.buf[n:]
        return d

    def send(self, data, op=1):
        data = data.encode() if isinstance(data, str) else data
        n = len(data)
        hdr = bytes([0x80 | op])
        if n < 126:
            hdr += bytes([0x80 | n])
        elif n < 65536:
            hdr += bytes([0xFE]) + struct.pack(">H", n)
        else:
            hdr += bytes([0xFF]) + struct.pack(">Q", n)
        # A zero mask is a valid mask that leaves the bytes as they are (no per-byte work here).
        with self.wlock:
            self.s.sendall(hdr + b"\0\0\0\0" + data)

    def read(self):
        while True:
            h = self._n(2)
            op, n = h[0] & 15, h[1] & 127
            if n == 126:
                n = struct.unpack(">H", self._n(2))[0]
            elif n == 127:
                n = struct.unpack(">Q", self._n(8))[0]
            data = self._n(n)
            if op == 9:
                self.send(data, 10)
            elif op == 8:
                raise EOFError
            elif op in (1, 2):
                return json.loads(data)

    def ask(self, **req):
        self.serial += 1
        rid = f"t{self.serial}"
        self.send(json.dumps(dict(req, id=rid)))
        while True:
            r = self.read()
            if r.get("id") == rid:
                return r

    def close(self):
        try:
            self.s.close()
        except OSError:
            pass


# ---------------------------------------------------------------- pictures for emotes

def png(seed, size=56):
    """A small PNG with its own colours (zlib-compressed rows)."""
    rnd = random.Random(seed)
    rows = b"".join(b"\0" + bytes(rnd.randrange(256) for _ in range(size * 3)) for _ in range(size))

    def chunk(t, d):
        return struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d) & 0xFFFFFFFF)
    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", size, size, 8, 2, 0, 0, 0))
            + chunk(b"IDAT", zlib.compress(rows, 1)) + chunk(b"IEND", b""))


def gif(seed, size=56, frames=24):
    """An animated GIF: frames of one flat colour each, uncompressed LZW (clear codes)."""
    rnd = random.Random(seed)
    out = bytearray(b"GIF89a" + struct.pack("<HH", size, size) + bytes([0xF7, 0, 0]))
    for _ in range(256):
        out += bytes(rnd.randrange(256) for _ in range(3))
    out += b"\x21\xFF\x0BNETSCAPE2.0\x03\x01\x00\x00\x00"
    for f in range(frames):
        out += b"\x21\xF9\x04\x04\x04\x00\x00\x00"  # 40 ms
        out += b"\x2C" + struct.pack("<HHHH", 0, 0, size, size) + b"\x00\x08"
        idx = rnd.randrange(256)
        # 9-bit codes, a clear code before every 254 pixels keeps the table from growing.
        bits, nbits, data = 0, 0, bytearray()
        codes = []
        for i in range(size * size):
            if i % 254 == 0:
                codes.append(256)
            codes.append(idx)
        codes.append(257)
        for c in codes:
            bits |= c << nbits
            nbits += 9
            while nbits >= 8:
                data.append(bits & 255)
                bits >>= 8
                nbits -= 8
        if nbits:
            data.append(bits & 255)
        for i in range(0, len(data), 255):
            block = data[i:i + 255]
            out += bytes([len(block)]) + block
        out += b"\x00"
    out += b"\x3B"
    return bytes(out)


class Pictures(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        count("emote fetched")
        seed = int("".join(ch for ch in self.path if ch.isdigit()) or "0")
        body = gif(seed) if ".gif" in self.path else png(seed)
        self.send_response(200)
        self.send_header("Content-Type", "image/gif" if ".gif" in self.path else "image/png")
        self.send_header("Content-Length", str(len(body)))
        self.send_header("Cache-Control", "max-age=3600")
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *a):
        pass


# ---------------------------------------------------------------- the automation

def sid():
    import uuid
    return str(uuid.uuid4())


CHAT_TRIGGERS = [133, 35010, 4003, 41001]


def automation():
    """Actions, commands, a queue and timers that keep the engine busy."""
    queue = {"id": sid(), "name": "torture blocking", "blocking": True}
    actions, commands, timers = [], [], []
    child = {"id": sid(), "name": "torture child", "group": "Torture", "triggers": [], "subActions": [
        {"type": 1003, "randomType": 0, "min": 1, "max": 1000},
        {"type": 123, "variableName": "x", "value": "%randomNumber%", "autoType": True},
        {"type": 99785, "name": "child runs", "operation": 0, "amount": "1", "persisted": False},
    ]}
    actions.append(child)
    for i in range(40):
        actions.append({"id": sid(), "name": f"torture chat {i}", "group": "Torture",
                        "concurrent": i % 2 == 0,
                        "triggers": [{"type": t} for t in CHAT_TRIGGERS],
                        "subActions": [
                            {"type": 99780, "input": "%message%", "pattern": r"(\w+)\s+(\w+)", "variableName": "w"},
                            {"type": 99782, "input": "%message%", "how": i % 4, "variableName": "shout"},
                            {"type": 99783, "input": "%message%", "separator": " ", "variableName": "part"},
                            {"type": 99785, "name": f"msgs{i}", "operation": 0, "amount": "1", "persisted": i == 0},
                            {"type": 99788, "name": f"last{i % 4}", "operation": 0, "value": "%user%", "persisted": False},
                            {"type": 122, "variableName": f"last message {i}", "value": "%message%",
                             "persisted": i < 5, "source": 0},
                            {"type": 120, "input": "%message%", "operation": 2, "value": "gg", "autoType": False,
                             "subActions": [
                                 {"type": 99901, "subActions": [{"type": 4, "actionId": child["id"], "runImmedately": True}]},
                                 {"type": 99902, "subActions": [{"type": 99784, "input": '{"a":{"b":[1,{"c":"%user%"}]}}',
                                                                  "path": "a.b[1].c", "variableName": "who"}]},
                             ]},
                        ]})
    blocking = {"id": sid(), "name": "torture queued", "group": "Torture", "queue": queue["id"],
                "triggers": [{"type": 18001, "eventName": "torture"}] if False else [],
                "subActions": [{"type": 1002, "value": 20},
                               {"type": 99785, "name": "queued runs", "operation": 0, "amount": "1", "persisted": False}]}
    actions.append(blocking)
    reply = {"id": sid(), "name": "torture reply", "group": "Torture", "triggers": [], "subActions": [
        {"type": 99720, "platforms": ["twitch", "kick", "youtube", "tiktok"], "text": "@%user% %command% %rawInput%"},
        {"type": 1003, "randomType": 0, "min": 1, "max": 100},
        {"type": 120, "input": "%randomNumber%", "operation": 4, "value": "5", "autoType": True, "subActions": [
            {"type": 99901, "subActions": [{"type": 4, "actionId": blocking["id"], "runImmedately": False}]},
            {"type": 99902, "subActions": []}]},
        {"type": 1020, "logLevel": 2, "message": "command %command% by %user%"},
    ]}
    for i in range(200):
        cid = sid()
        commands.append({"id": cid, "name": f"torture {i}", "enabled": True, "command": f"!t{i}",
                         "mode": 0, "location": 0, "group": "Torture", "sources": 2**31 - 1,
                         "globalCooldown": 0, "userCooldown": 0, "caseSensitive": False})
        reply["triggers"].append({"type": 401, "commandId": cid})
    actions.append(reply)
    event = {"id": sid(), "name": "torture event", "group": "Torture", "concurrent": True,
             "triggers": [{"type": 18001, "eventName": "torture"}, {"type": 101}, {"type": 103}, {"type": 107},
                          {"type": 102}, {"type": 41002}],
             "subActions": [{"type": 99785, "name": "events", "operation": 0, "amount": "1", "persisted": True},
                            {"type": 122, "variableName": "last event user", "value": "%user%", "persisted": True,
                             "source": 0},
                            {"type": 1031, "signalName": "torture", "queueSignal": False, "customArgs": {}}]}
    actions.append(event)
    for i in range(5):
        tid = sid()
        timers.append({"id": tid, "name": f"torture timer {i}", "enabled": True, "interval": 1,
                       "repeat": True, "lines": 0, "randomInterval": False, "upperInterval": 0})
        actions.append({"id": sid(), "name": f"torture timed {i}", "group": "Torture",
                        "triggers": [{"type": 701, "timerId": tid}],
                        "subActions": [{"type": 99785, "name": "timer ticks", "operation": 0, "amount": "1",
                                        "persisted": False}]})
    return queue, actions, commands, timers


def install(ws):
    queue, actions, commands, timers = automation()
    # A timer can be on only once an action uses it: saved off first, turned on after the actions.
    off = [dict(t, enabled=False) for t in timers]
    for what, items in (("queue", [queue]), ("command", commands), ("timer", off), ("action", actions),
                        ("timer", timers)):
        for item in items:
            r = ws.ask(request="StreamerzSave", what=what, item=item)
            if r.get("status") != "ok":
                failed(f"save {what}", r)
    for i in range(2000):
        ws.ask(request="StreamerzSave", what="global",
               item={"name": f"torture global {i}", "value": "x" * (i % 200), "persisted": i % 2 == 0})
    return actions


# ---------------------------------------------------------------- the load

WORDS = ("gg hello lol what pog kekw nice clip !t1 that was insane bro mods ban him actually based "
         "chat is this real first time here love the stream hype").split()
ODD = ["Привет всем", "こんにちは世界", "مرحبا بالجميع", "👀🔥💯🎉", "z̷̢̛̤a̸̡l̶̰g̵̙o̷͎", "ＷＩＤＥ ｔｅｘｔ",
       "‮right to left", "a" * 480, "🏳️‍🌈👨‍👩‍👧‍👦 families", "tab\there", "ŀ\u0000nul?"]
PLATFORMS = ["twitch", "kick", "youtube", "tiktok"]
ROLES = ["viewer"] * 20 + ["subscriber"] * 5 + ["vip", "moderator"]
viewers = [0]


def message(rnd):
    r = rnd.random()
    if r < 0.12:
        return f"!t{rnd.randrange(220)} {' '.join(rnd.choices(WORDS, k=3))}", []
    if r < 0.2:
        return rnd.choice(ODD), []
    words = rnd.choices(WORDS, k=rnd.randrange(1, 14))
    emotes = []
    if rnd.random() < 0.35:
        for _ in range(rnd.randrange(1, 4)):
            n = rnd.randrange(3000)  # distinct pictures, so the cache fills and must let go
            name = f"Emo{n}"
            ext = "gif" if n % 5 == 0 else "png"
            emotes.append([name, f"http://127.0.0.1:{IMG_PORT}/e{n}.{ext}"])
            words.insert(rnd.randrange(len(words) + 1), name)
    return " ".join(words), emotes


def chatter(index, per_second):
    rnd = random.Random(index)
    ws = Ws()
    next_at = time.monotonic()
    while not stop_all.is_set():
        if not burst.is_set():
            time.sleep(0.05)
            next_at = time.monotonic()
            continue
        next_at += 1 / per_second
        delay = next_at - time.monotonic()
        if delay > 0:
            time.sleep(delay)
        platform = rnd.choice(PLATFORMS)
        # Mostly regulars, some brand new names all along (the community grows).
        if not REGULARS and rnd.random() < 0.3:
            viewers[0] += 1
            user = f"viewer{index}x{viewers[0]}"
        else:
            user = f"viewer{index}x{rnd.randrange(500 if REGULARS else max(1, min(viewers[0], 500)))}"
        text, emotes = message(rnd)
        t = time.monotonic()
        try:
            r = ws.ask(request="InjectChat", platform=platform, user=user, role=rnd.choice(ROLES), text=text,
                       emotes=emotes, badges=[{"name": "subscriber", "version": 1,
                                               "imageUrl": f"http://127.0.0.1:{IMG_PORT}/b{rnd.randrange(20)}.png"}])
            took("chat", time.monotonic() - t)
            count("chat")
            if r.get("status") != "ok":
                failed("chat", r)
        except (OSError, EOFError) as e:
            failed("chat", e)
            time.sleep(0.5)
            ws = Ws()


def subscriber(reads):
    """A client subscribed to everything; one that never reads tests the server's patience. A reader that
    falls too far behind is let go by Streamerz (counted) and comes back."""
    def connect():
        ws = Ws()
        ws.s.settimeout(None)
        ws.ask(request="Subscribe", events={"General": ["Custom"], "Twitch": ["ChatMessage", "Follow", "Sub", "Raid", "Cheer"],
                                             "Kick": ["ChatMessage"], "YouTube": ["Message"], "TikTok": ["Chat", "Gift"],
                                             "Raw": ["Action", "SubAction", "ActionCompleted"], "Command": ["Triggered"]})
        return ws
    ws = connect()
    hangups = select.POLLRDHUP | select.POLLHUP | select.POLLERR
    if not reads:
        closed = select.poll()
        closed.register(ws.s, hangups)
    while not stop_all.is_set():
        if reads:
            try:
                ws.read()
                count("events received")
            except (OSError, EOFError):
                count("subscribers let go")
                try:
                    ws = connect()
                except (OSError, EOFError, RuntimeError) as e:
                    failed("subscriber", e)
                    return
        else:
            # A half-close is visible even while the socket still has unread event bytes.
            if closed.poll(1000):
                count("stalled subscribers let go")
                closed.unregister(ws.s)
                ws.close()
                try:
                    ws = connect()
                    closed.register(ws.s, hangups)
                except (OSError, EOFError, RuntimeError) as e:
                    failed("subscriber", e)
                    return
    ws.close()


def churn():
    while not stop_all.is_set():
        if not burst.is_set():
            time.sleep(0.1)
            continue
        t = time.monotonic()
        try:
            ws = Ws()
            ws.ask(request="Subscribe", events={"Twitch": ["ChatMessage"]})
            ws.ask(request="GetActions")
            ws.ask(request="GetGlobals", persisted=True)
            ws.close()
            took("connect+ask+leave", time.monotonic() - t)
            count("clients churned")
        except (OSError, EOFError) as e:
            failed("churn", e)
        time.sleep(0.15)


def doaction_ws(name):
    ws = Ws()
    while not stop_all.is_set():
        if not burst.is_set():
            time.sleep(0.1)
            continue
        t = time.monotonic()
        try:
            r = ws.ask(request="DoAction", action={"name": name}, args={"user": "torture", "rawInput": "x"})
            took("DoAction ws", time.monotonic() - t)
            count("DoAction ws")
            if r.get("status") != "ok":
                failed("DoAction ws", r)
        except (OSError, EOFError) as e:
            failed("DoAction ws", e)
            ws = Ws()
        time.sleep(0.01)


def doaction_http(name):
    while not stop_all.is_set():
        if not burst.is_set():
            time.sleep(0.1)
            continue
        t = time.monotonic()
        try:
            req = urllib.request.Request(f"http://127.0.0.1:{HTTP_PORT}/DoAction", method="POST",
                                         data=json.dumps({"action": {"name": name}, "args": {"user": "web"}}).encode(),
                                         headers={"Content-Type": "application/json"})
            urllib.request.urlopen(req, timeout=10).read()
            took("DoAction http", time.monotonic() - t)
            count("DoAction http")
        except OSError as e:
            failed("DoAction http", e)
            time.sleep(0.5)
        time.sleep(0.05)


def events():
    ws = Ws()
    rnd = random.Random(7)
    while not stop_all.is_set():
        if not burst.is_set():
            time.sleep(0.1)
            continue
        kind = rnd.randrange(6)
        u = f"fan{rnd.randrange(100000)}"
        try:
            if kind == 0:
                ws.ask(request="FireTrigger", trigger=101, args={"user": u})
            elif kind == 1:
                ws.ask(request="FireTrigger", trigger=103, args={"user": u, "tier": "1000"})
            elif kind == 2:
                ws.ask(request="FireTrigger", trigger=107, args={"user": u, "viewers": rnd.randrange(500)})
            elif kind == 3:
                ws.ask(request="FireTrigger", trigger=102, args={"user": u, "bits": rnd.randrange(1, 5000)})
            elif kind == 4:
                ws.ask(request="InjectTikTokEvent", event="gift",
                       data={"user": u, "giftName": "Rose", "giftId": 5655, "repeatCount": rnd.randrange(1, 50)})
            else:
                ws.ask(request="FireTrigger", trigger="torture", args={"user": u})
            count("platform events")
        except (OSError, EOFError) as e:
            failed("events", e)
            ws = Ws()
        time.sleep(0.2)


def pages(names):
    """Every page in turn; the chat page for a while under the flood; the window closed and opened."""
    ws = Ws()
    rnd = random.Random(3)
    loop = 0
    while not stop_all.is_set():
        if not burst.is_set():
            time.sleep(0.1)
            continue
        loop += 1
        for name in names:
            if stop_all.is_set() or not burst.is_set():
                break
            t = time.monotonic()
            r = ws.ask(request="StreamerzUi", do=f"page {name}")
            # Ready means the page drew what the core sent.
            for _ in range(200):
                if ws.ask(request="StreamerzUi", do="pageready").get("result") == "true":
                    break
                time.sleep(0.005)
            took("page switch", time.monotonic() - t)
            count("pages shown")
            if r.get("result") != "ok":
                failed("page", f"{name}: {r}")
            time.sleep(rnd.uniform(0.1, 0.4))
        ws.ask(request="StreamerzUi", do="page Chat")
        time.sleep(8)
        if loop % 3 == 0:
            ws.ask(request="StreamerzUi", do="toggle")
            time.sleep(2)
            ws.ask(request="StreamerzUi", do="toggle")
            count("window reopened")
            time.sleep(3)


# ---------------------------------------------------------------- sampling

TCK = os.sysconf("SC_CLK_TCK")


def tree(pid):
    kids = {}
    for p in os.listdir("/proc"):
        if p.isdigit():
            try:
                st = open(f"/proc/{p}/stat").read()
                kids.setdefault(int(st[st.rindex(")") + 2:].split()[1]), []).append(int(p))
            except OSError:
                pass
    out, todo = [], [pid]
    while todo:
        p = todo.pop()
        out.append(p)
        todo += kids.get(p, [])
    return out


def proc(pid):
    s = {}
    try:
        st = open(f"/proc/{pid}/stat").read()
        f = st[st.rindex(")") + 2:].split()
        s["cpu"] = (int(f[11]) + int(f[12])) / TCK
        for line in open(f"/proc/{pid}/status"):
            k, _, v = line.partition(":")
            if k in ("VmRSS", "VmHWM", "RssAnon", "RssFile"):
                s[k] = int(v.split()[0]) / 1024
            elif k == "Threads":
                s["threads"] = int(v)
        for line in open(f"/proc/{pid}/smaps_rollup"):
            k, _, v = line.partition(":")
            if k == "Pss":
                s["Pss"] = int(v.split()[0]) / 1024
        s["fds"] = len(os.listdir(f"/proc/{pid}/fd"))
        s["pid"] = pid
        s["cmd"] = open(f"/proc/{pid}/cmdline", "rb").read().replace(b"\0", b" ").decode(errors="replace")
    except (OSError, ValueError):
        return None
    return s


def roles(root):
    """{'core': stats, 'window': stats} (the window: the child started with --frontend)."""
    out = {}
    for pid in tree(root):
        s = proc(pid)
        if not s:
            continue
        if pid == root:
            out["core"] = s
        elif "--frontend" in s["cmd"]:
            out["window"] = s
    return out


def sb_root():
    for p in os.listdir("/proc"):
        if p.isdigit():
            try:
                if b"Streamer.bot.exe" in open(f"/proc/{p}/cmdline", "rb").read():
                    return int(p)
            except OSError:
                pass
    return None


samples = []


def sampler(root, t0):
    while not stop_all.wait(1.0):
        r = roles(root) if not SB else {"core": proc(root)}
        with lock:
            c = dict(counts)
        samples.append({"t": round(time.monotonic() - t0, 1), "burst": burst.is_set(), "counts": c,
                        **{k: {kk: vv for kk, vv in v.items() if kk != "cmd"} for k, v in r.items() if v}})


# ---------------------------------------------------------------- run

def quantiles(xs):
    if not xs:
        return None
    xs = sorted(xs)
    q = lambda f: round(xs[min(len(xs) - 1, int(len(xs) * f))], 2)
    return {"n": len(xs), "p50": q(.5), "p95": q(.95), "p99": q(.99), "max": round(xs[-1], 1)}


def slope(points):
    """Least squares MB per hour through (seconds, MB)."""
    if len(points) < 2:
        return None
    xs, ys = [p[0] for p in points], [p[1] for p in points]
    mx, my = statistics.mean(xs), statistics.mean(ys)
    den = sum((x - mx) ** 2 for x in xs)
    return round(3600 * sum((x - mx) * (y - my) for x, y in zip(xs, ys)) / den, 2) if den else None


def wait_http(action_id=None):
    deadline = time.monotonic() + 15
    url = f"http://127.0.0.1:{HTTP_PORT}/GetActions"
    while True:
        try:
            with urllib.request.urlopen(url, timeout=1) as response:
                reply = json.load(response)
                actions = reply.get("actions") if isinstance(reply, dict) else None
                if isinstance(actions, list) and (action_id is None or any(
                        isinstance(action, dict) and action.get("id") == action_id for action in actions)):
                    return
                why = "unexpected GetActions reply"
        except (OSError, ValueError) as e:
            why = str(e)
        if time.monotonic() >= deadline:
            raise RuntimeError(f"HTTP server at {url} is not ready: {why}")
        time.sleep(0.1)


def stop_app(app):
    if app and app.poll() is None:
        try:
            os.killpg(app.pid, signal.SIGTERM)
            app.wait(15)
        except subprocess.TimeoutExpired:
            os.killpg(app.pid, signal.SIGKILL)
            app.wait()
        except ProcessLookupError:
            app.wait()


def main():
    home = tempfile.mkdtemp(prefix="torture-home-")
    env = {k: v for k, v in os.environ.items() if k not in ("WAYLAND_DISPLAY", "STREAMERZ_CONFIG")}
    if "--wayland" in A:
        env["WAYLAND_DISPLAY"] = opt("--wayland", "wayland-1")
        env.pop("DISPLAY", None)
    else:
        env["DISPLAY"] = opt("--display", ":99")
    app = None
    if SB:
        root = sb_root()
        if not root:
            sys.exit("Streamer.bot is not running (dev/sb.sh start)")
    else:
        os.makedirs(f"{home}/streamerz")
        json.dump({"start_hidden": HIDDEN, "locale": "en_US", "updates": "ignore",
                   "websockets": {"autoStart": True, "port": PORT},
                   "http": {"autoStart": True, "port": HTTP_PORT}},
                  open(f"{home}/streamerz/streamerz.json", "w"))
        env.update(XDG_CONFIG_HOME=home, XDG_DATA_HOME=f"{home}/data", XDG_CACHE_HOME=f"{home}/cache",
                   XDG_STATE_HOME=f"{home}/state", STREAMERZ_DEV="1", STREAMERZ_DEV_PORT=str(PORT))
        log = open(f"{OUT}/streamerz.log", "wb")
        app = subprocess.Popen([BIN] + (["--hidden"] if HIDDEN else []), env=env, stdout=log, stderr=log,
                               start_new_session=True)
        root = app.pid
    try:
        for _ in range(300):
            try:
                ws = Ws(timeout=1)
                break
            except (OSError, EOFError):
                time.sleep(0.1)
        else:
            raise RuntimeError(f"no WebSocket server on port {PORT}")
        ws.s.settimeout(30)
        if not SB:
            http = ws.ask(request="StreamerzSave", what="server_http",
                          item={"address": "127.0.0.1", "port": HTTP_PORT, "autoStart": True})
            if http.get("status") != "ok":
                raise RuntimeError(f"cannot enable the HTTP server: {http}")
            for p in PLATFORMS:
                ws.ask(request="SimulateChatConnection", platform=p, connected=True)
            actions = install(ws)
            reply = next(action for action in actions if action["name"] == "torture reply")
            wait_http(reply["id"])
        else:
            wait_http()
        ws.close()
        server = http.server.ThreadingHTTPServer(("127.0.0.1", IMG_PORT), Pictures)
    except (OSError, EOFError, RuntimeError, ValueError) as e:
        stop_app(app)
        shutil.rmtree(home, ignore_errors=True)
        sys.exit(str(e))
    threading.Thread(target=server.serve_forever, daemon=True).start()
    t0 = time.monotonic()
    threads = [threading.Thread(target=sampler, args=(root, t0), daemon=True)]
    page_names = []
    if not SB:
        if not HIDDEN:
            page_names = ["Chat", "Stream", "Accounts", "Community", "Moderation", "Polls", "Rewards", "Actions",
                          "Commands", "Timers", "Files", "Overlays", "Sounds", "Queues", "Groups", "Plugins",
                          "Servers", "Stream Apps", "Integrations", "Donations", "Globals", "History", "Settings",
                          "MCP", "Log"]
        name = "torture reply"
    else:
        name = opt("--action", "torture reply")
    print(f"out: {OUT}", flush=True)
    per = RATE / 8
    queue = mp.Queue()
    # Two subscribers never read (a frozen page, a stuck script), unless --no-stall.
    jobs = [(subscribers, (20, 20 if "--no-stall" in A else 18))]
    if not SERVER_ONLY:
        jobs += [(chatter, (i, per)) for i in range(8)]
        jobs += [(events, ())]
        if page_names:
            jobs += [(pages, (page_names,))]
    jobs += [(churn, ()) for _ in range(2)]
    jobs += [(doaction_ws, (name,)) for _ in range(4)]
    jobs += [(doaction_http, (name,)) for _ in range(2)]
    workers = [mp.Process(target=worker, args=(queue, fn, args), daemon=True) for fn, args in jobs]
    threads.append(threading.Thread(target=collect, args=(queue,), daemon=True))
    for t in threads + workers:
        t.start()
    time.sleep(10)
    settled = []
    per_cycle = MINUTES * 60 / CYCLES
    for c in range(CYCLES):
        burst.set()
        print(f"cycle {c + 1}/{CYCLES}: load", flush=True)
        time.sleep(max(10, per_cycle - 60))
        burst.clear()
        print(f"cycle {c + 1}/{CYCLES}: quiet", flush=True)
        time.sleep(60)
        if samples:
            settled.append(samples[-1])
        if app and app.poll() is not None:
            print("Streamerz exited!", flush=True)
            break
    # Idle CPU after everything.
    s0 = samples[-1]
    time.sleep(20)
    s1 = samples[-1]
    stop_all.set()
    for w in workers:
        w.join(5)
    queue.put(None)
    threads[-1].join(5)
    alive = app is None or app.poll() is None
    stop_app(app)
    server.shutdown()
    summary = {"target": "Streamer.bot" if SB else BIN, "alive": alive, "minutes": MINUTES, "cycles": CYCLES,
               "rate": RATE, "hidden": HIDDEN, "counts": counts, "errors": errors,
               "latency_ms": {k: quantiles(v) for k, v in lat.items()}}
    for role in ("core", "window"):
        series = [s for s in samples if role in s]
        if not series:
            continue
        peak = max(series, key=lambda s: s[role]["VmRSS"])
        after = [(s["t"], s[role]["VmRSS"]) for s in settled if role in s]
        anon = [(s["t"], s[role].get("RssAnon", 0)) for s in settled if role in s]
        burst_cpu = [b for a, b in zip(series, series[1:]) if b["burst"] and a["burst"]]
        # CPU is counted per process: a window closed and opened again starts its count over.
        cpu = [100 * (b[role]["cpu"] - a[role]["cpu"]) / max(0.1, b["t"] - a["t"])
               for a, b in zip(series, series[1:]) if a["burst"] and b["burst"] and role in a
               and a[role].get("pid") == b[role].get("pid")]
        summary[role] = {
            "rss_first": series[0][role]["VmRSS"], "rss_peak": peak[role]["VmRSS"],
            "hwm": max(s[role].get("VmHWM", 0) for s in series),
            "processes": len({s[role].get("pid") for s in series}),
            "rss_after_each_quiet": [round(v, 1) for _, v in after],
            "anon_after_each_quiet": [round(v, 1) for _, v in anon],
            "leak_mb_per_hour_rss": slope(after), "leak_mb_per_hour_anon": slope(anon),
            "threads_max": max(s[role]["threads"] for s in series), "fds_max": max(s[role]["fds"] for s in series),
            "fds_last": series[-1][role]["fds"],
            "cpu_burst_mean_pct": round(statistics.mean(cpu), 1) if cpu else None,
            "cpu_burst_max_pct": round(max(cpu), 1) if cpu else None,
            "cpu_idle_pct": round(100 * (s1[role]["cpu"] - s0[role]["cpu"]) / max(0.1, s1["t"] - s0["t"]), 2)
            if role in s0 and role in s1 and s0[role].get("pid") == s1[role].get("pid") else None,
        }
    json.dump(samples, open(f"{OUT}/samples.json", "w"))
    json.dump(summary, open(f"{OUT}/summary.json", "w"), indent=1)
    print(json.dumps(summary, indent=1))
    if not SB:
        shutil.rmtree(home, ignore_errors=True)


if __name__ == "__main__":
    main()

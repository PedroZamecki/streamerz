#!/usr/bin/env python3
"""Use a web page in a floating window by hand on Hyprland, Sway and X11: clicks, wheel, typing, lock, and what it costs.

    cargo build --profile fast -p streamerz-floating --example floating --features streamerz-floating/test-support &&
        python3 -P dev/floating-web.py
"""
import argparse
from concurrent.futures import ProcessPoolExecutor
from contextlib import ExitStack
import json
import os
from pathlib import Path
import subprocess as sp
import sys
import time

HERE = Path(__file__).resolve().parent
sys.path.append(str(HERE))
from floating import Pointer, Surface, private_bus, private_desktop, wait
from floating_pages import CHATS, HIGH, MEDIA, WIDE, judge

SIZE = (960, 640)
# What happens in the page is said in its colours, which is all this test can see of it.
PAGE = """<style>html,body{background:white}body{margin:0;height:2000px;font:20px sans-serif;color:#fff}#a{position:fixed;left:20px;top:20px;width:80px;
height:60px;background:#f00}#b{position:fixed;left:20px;top:100px;width:120px;font-size:20px}#c{position:fixed;left:200px;top:20px;
width:80px;height:60px;background:#00f}
.chat-input{position:fixed;left:300px;top:50px;background:#f00;width:40px;height:24px}
#theme{position:fixed;top:15px;left:300px;width:40px;height:24px;background:red}
@media(prefers-color-scheme:dark){#theme{background:lime}}
#custom{position:fixed;top:95px;left:300px;width:40px;height:24px;background:red}
</style><div class="chat-input"></div><div id=theme></div><div id=custom class="chat-line__message"></div><div id=a></div><input id=b><div id=c></div><script>
setTimeout(()=>{const late=document.createElement("div");late.style="position:fixed;inset:0;background:white;z-index:-1";
document.body.appendChild(late)},80);
if(window.AudioContext)new AudioContext();
a.onclick=()=>a.style.background=a.style.background?'#fff':'#0f0';b.oninput=()=>{if(b.value=='rose')c.style.background='#ff0'};
onscroll=()=>c.style.background='#f0f'</script>"""


def tree(pid):
    kids = Path(f"/proc/{pid}/task/{pid}/children").read_text().split()
    return [pid, *(p for kid in kids for p in tree(int(kid)))]


def name(pid):
    return Path(f"/proc/{pid}/comm").read_text().strip()


def cost(pid, below=True):
    """Memory of a process and all below it, shared parts split between who shares them, and its processor time."""
    memory = cpu = 0
    for p in tree(pid) if below else [pid]:
        try:
            memory += int(Path(f"/proc/{p}/smaps_rollup").read_text().split("Pss:")[1].split()[0]) / 1024
            cpu += sum(map(int, Path(f"/proc/{p}/stat").read_text().rsplit(")", 1)[1].split()[11:13]))
        except (FileNotFoundError, PermissionError):
            pass
    return memory, cpu / os.sysconf("SC_CLK_TCK")


def measure(args, kind, app, state):
    before = {p: cost(p, False) for p in tree(app.app.pid)}
    time.sleep(args.seconds)
    memory = cost(app.app.pid)[0]
    used = {p: cost(p, False)[1] - was[1] for p, was in before.items()}
    each = ", ".join(f"{name(p)} {100 * n / args.seconds:.1f}" for p, n in used.items() if n)
    total = 100 * sum(used.values()) / args.seconds
    print(f"{kind} {state}: {memory:.0f} MB, {total:.2f}% CPU ({each})", flush=True)
    return total


MOVING = """<style>body{margin:0;font:700 40px sans-serif;color:#fff}div{position:fixed;left:20px;top:80px;background:#6d28d9;
padding:20px;animation:a 2s linear infinite alternate}@keyframes a{to{transform:translateX(180px)}}</style><div>Rose</div>"""
STILL = MOVING.replace("animation", "no")


def desktop(stack, kind):
    env, size, scale, _ = private_desktop(stack, kind, SIZE)
    private_bus(stack, env)
    return env, size, scale


def costs(args, kind, state, body):
    """What a locked page costs, by itself."""
    with ExitStack() as stack:
        env, size, scale = desktop(stack, kind)
        page = Path(env["HOME"]) / "page.html"
        page.write_text(body)
        app = Surface(args.bin, env, log=sp.DEVNULL)
        stack.callback(app.close)
        app.send(settings=dict(content="web", locked=True, x=100, y=80, width=400, height=300),
                 page=dict(url=page.as_uri(), zoom=100, transparent=True, muted=True), title="Page")
        wait(lambda: {"page": "ready"} in app.events, 15)
        time.sleep(3)
        measure(args, kind, app, state)


def run(args, kind):
    with ExitStack() as stack:
        env, size, scale = desktop(stack, kind)
        desk = Pointer(kind, env, stack, size, scale)
        if kind == "x11":
            desk.run("xsetroot", "-solid", "#29465b")  # Transparent black is black on an uncomposited desktop.
        if kind == "composite":
            desk.composite()
        page = Path(env["HOME"]) / "page.html"
        page.write_text(PAGE)
        out = args.out / kind
        out.mkdir(parents=True, exist_ok=True)
        with (out / "app.log").open("w") as log:
            app = Surface(args.bin, env, log=log)
        stack.callback(app.close)
        settings = dict(content="web", locked=False, x=100, y=80, width=400, height=300)
        web = dict(url=page.as_uri(), zoom=100, transparent=True, muted=True,
                   onlyMessages=True, chat="twitch", css="#custom{background:lime}")

        def send(**changes):
            settings.update(changes)
            app.send(settings=settings, page=web, title="Chat", lockLabel="Lock", hint="Lock it and clicks go to the game")

        def shot(name):
            time.sleep(1 if kind == "hyprland" else .5)  # Hyprland fades windows in.
            image = desk.look()
            image.save(out / f"{name}.png")
            return image
        send()
        wait(lambda: any(e.get("page") for e in app.events), 15)
        assert {"page": "ready"} in app.events, app.events
        if kind == "hyprland":
            time.sleep(6)  # Its own notice goes away.
        at = lambda x, y: (100 + x, 80 + 34 + y)
        wait(lambda: desk.look().getpixel(at(50, 50)) == (255, 0, 0), 10)
        first = shot("open")
        assert first.getpixel(at(50, 50)) == (255, 0, 0), first.getpixel(at(50, 50))
        empty = first.getpixel((40, 400))
        assert first.getpixel(at(330, 200)) == empty, "not see-through"
        assert first.getpixel(at(320, 25)) == (0, 255, 0), "dark preference missing"
        assert first.getpixel(at(320, 105)) == (0, 255, 0), "user CSS did not win"
        assert first.getpixel(at(320, 65)) == (255, 0, 0), "chat controls hidden while unlocked"
        web["transparent"] = False
        send()
        assert shot("solid").getpixel(at(330, 200)) == (255, 255, 255), "page color was not restored"
        web["transparent"] = True
        send()
        assert shot("transparent").getpixel(at(330, 200)) == empty
        desk.hand("to", *at(50, 50)); desk.hand("down"); desk.hand("up")
        assert shot("clicked").getpixel(at(25, 25)) == (0, 255, 0), "the click did not reach the page"
        desk.hand("to", *at(60, 112)); desk.hand("down"); desk.hand("up")
        time.sleep(.2)
        desk.run(*(["wtype", "-s", "300", "rose"] if desk.wayland else ["xdotool", "type", "rose"]))
        try:
            wait(lambda: desk.look().getpixel(at(240, 50)) == (255, 255, 0), 3)
        finally:
            shot("typed")
        desk.hand("wheel", 3)
        assert shot("scrolled").getpixel(at(240, 50)) == (255, 0, 255), "the wheel did not reach the page"
        send(locked=True)
        locked = shot("locked")
        assert locked.getpixel(at(320, 65)) == empty, "chat input visible while locked"
        web["onlyMessages"] = False
        send()
        assert shot("controls").getpixel(at(320, 65)) == (255, 0, 0), "controls did not come back"
        web["onlyMessages"] = True
        send()
        # Both ends of the box, which is 60 high: where it was before.
        ends = [at(25, 22), at(25, 77)]
        assert all(locked.getpixel(p) == (0, 255, 0) for p in ends), "the page is gone or moved once locked"
        assert locked.getpixel((300, 90)) == empty, "something is left of the bar"
        desk.hand("to", *at(50, 50)); desk.hand("down"); desk.hand("up")
        assert shot("through").getpixel(at(25, 25)) == (0, 255, 0), "a click reached the locked page"
        send(y=0)
        assert shot("top").getpixel((125, 25)) == (0, 255, 0), "the page does not reach the top of the screen"
        send(y=80)
        time.sleep(6)  # The scroll bar fades away first.
        log = (out / "app.log").read_text(errors="replace")
        assert not any(word in log for word in ("CRITICAL", "autoaudiosink not found", "session D-Bus", "dbus-launch")), log
        assert measure(args, kind, app, "still") < .5, "a still page costs something"


def chats(args, kind):
    """The chats of the platforms, a page with sound, and a preview that dodges the mouse."""
    size = (960, 640)
    with ExitStack() as stack:
        env, size, scale, _ = private_desktop(stack, kind, size)
        private_bus(stack, env)
        desk = Pointer(kind, env, stack, size, scale)
        if kind == "x11":
            desk.run("xsetroot", "-solid", "#29465b")  # Transparent black is black on an uncomposited desktop.
        if kind == "composite":
            desk.composite()
        out = args.out / kind
        out.mkdir(parents=True, exist_ok=True)
        with (out / "chats.log").open("w") as log:
            app = Surface(args.bin, env, log=log)
        stack.callback(app.close)
        settings = dict(content="web", locked=False, x=20, y=20, width=WIDE, height=HIGH + 34)
        web = dict(zoom=100, transparent=True, muted=True, onlyMessages=True, css="", script="", opacity=100)
        if kind == "hyprland":
            time.sleep(6)  # Its own notice goes away.
        empty = desk.look().getpixel((700, 500))
        bad = []

        def send(more={}, **changes):
            settings.update(changes)
            app.send(settings=settings, page=web, title="Chat", lockLabel="Lock", hint="", **more)

        def ready(times):
            wait(lambda: [e.get("page") for e in app.events].count("ready") >= times, 15)

        def picture(name):
            image = desk.look()
            image.save(out / f"{name}.png")
            look = lambda x, y: image.getpixel((20 + x, 54 + y))
            seen = lambda c: None if c == empty else c
            return (lambda x, y: seen(look(x, y)),
                    lambda x, y, w, h: [seen(look(i, j)) for j in range(y, y + h) for i in range(x, x + w)])

        def see(name, chat):
            """Again until it is right: how long a desktop takes to show something is not what this asks."""
            end = time.monotonic() + 4
            while True:
                wrong = judge(*picture(name), chat, settings["locked"], web["onlyMessages"])
                if not wrong or time.monotonic() > end:
                    return bad.extend(f"{name}: {w}" for w in wrong)
                time.sleep(.2)

        for turn, (chat, (body, _)) in enumerate(CHATS.items(), 1):
            page = Path(env["HOME"]) / f"{chat}.html"
            page.write_text(body)
            web.update(url=page.as_uri(), chat=chat)
            send(locked=False)
            ready(turn)
            time.sleep(1.2)  # It made itself again by now.
            see(f"{chat}-open", chat)
            send(locked=True)
            see(f"{chat}-locked", chat)
            web["onlyMessages"] = False
            send()
            see(f"{chat}-all", chat)
            web["onlyMessages"] = True

        page.with_name("media.html").write_text(MEDIA)
        web.update(url=page.with_name("media.html").as_uri(), chat="", transparent=False)
        send(locked=False)
        ready(len(CHATS) + 1)
        try:
            wait(lambda: picture("media")[0](150, 130) == (0, 255, 0), 5)
        except TimeoutError:
            bad.append("a page with sound stopped")

        # The form is open. The mouse goes where the window is, and the window goes away from it.
        room = (size[0] - 560) // 2 - 10
        web.update(url=(page.parent / "kick.html").as_uri(), chat="kick", transparent=True)
        send(dict(editing=True), width=room)
        ready(len(CHATS) + 2)
        time.sleep(1.2)
        before = desk.look()
        before.save(out / "preview.png")
        card = CHATS["kick"][1]
        # Go to the visible card. On X11 without a compositor a clear pixel is a hole through the window.
        near = lambda c: all(abs(a - b) <= 2 for a, b in zip(c, card))
        card_y = lambda image, x: next((y for y in range(0, 220) if near(image.getpixel((x, y)))), None)
        y = card_y(before, 40)
        assert y is not None, "the preview is missing"
        desk.hand("to", 40, y + 4)
        time.sleep(1)
        after = desk.look()
        after.save(out / "preview-dodged.png")
        if card_y(after, 40) is not None or card_y(after, size[0] - 40) is None:
            bad.append("the preview does not dodge the mouse")
        said = (out / "chats.log").read_text(errors="replace")
        bad += [line for line in said.splitlines() if "CRITICAL" in line or "GStreamer" in line]
        assert not bad, "\n".join(bad)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--bin", type=Path, default=Path("target/fast/examples/floating"))
    parser.add_argument("--out", type=Path, default=Path("target/floating-web"))
    parser.add_argument("--seconds", type=int, default=5)
    parser.add_argument("--costs", action="store_true", help="only measure a still and a moving page, one after the other")
    parser.add_argument("--on", nargs="*", default=["hyprland", "sway", "scaled", "x11", "composite"])
    parser.add_argument("--only", choices=["chats", "run"])
    args = parser.parse_args()
    with ProcessPoolExecutor(1 if args.costs else 4) as pool:
        if args.costs:
            for kind in args.on:
                for state, body in (("still", STILL), ("moving", MOVING)):
                    pool.submit(costs, args, kind, state, body).result()
            sys.exit()
        jobs = {f"{kind} {job.__name__}": pool.submit(job, args, kind) for job in (chats, run) for kind in args.on
                if not args.only or job.__name__ == args.only}
        for kind, done in jobs.items():
            print(kind, repr(done.exception()) if done.exception() else "passed", flush=True)
        for done in jobs.values():
            done.result()

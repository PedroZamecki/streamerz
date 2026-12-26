#!/usr/bin/env python3
"""Use a web page in a floating window by hand on Hyprland, Sway and X11: clicks, wheel, typing, lock, and what it costs.

    cargo build -p streamerz-floating --example floating --features test-support && python3 -P dev/floating-web.py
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
from floating import Pointer, Surface, display, wait

SIZE = (960, 640)
# What happens in the page is said in its colours, which is all this test can see of it.
PAGE = """<style>body{margin:0;height:2000px;font:20px sans-serif;color:#fff}#a{position:fixed;left:20px;top:20px;width:80px;
height:60px;background:#f00}#b{position:fixed;left:20px;top:100px;width:120px;font-size:20px}#c{position:fixed;left:200px;top:20px;
width:80px;height:60px;background:#00f}</style><div id=a></div><input id=b><div id=c></div><script>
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
    if kind != "hyprland":
        return stack.enter_context(display("wayland" if kind == "sway" else "x11", "gles2", "%dx%d" % SIZE)), SIZE, 1
    import importlib.util
    spec = importlib.util.spec_from_file_location("motion", HERE / "floating-motion.py")
    motion = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(motion)
    return motion.hyprland(stack)[0], (1536, 864), 1.25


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
        page = Path(env["HOME"]) / "page.html"
        page.write_text(PAGE)
        out = args.out / kind
        out.mkdir(parents=True, exist_ok=True)
        with (out / "app.log").open("w") as log:
            app = Surface(args.bin, env, log=log)
        stack.callback(app.close)
        settings = dict(content="web", locked=False, x=100, y=80, width=400, height=300)
        web = dict(url=page.as_uri(), zoom=100, transparent=True, muted=True)

        def send(**changes):
            settings.update(changes)
            app.send(settings=settings, page=web, title="Page", lockLabel="Lock", hint="Lock it and clicks go to the game")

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
        first = shot("open")
        at = lambda x, y: (100 + x, 80 + 34 + y)
        assert first.getpixel(at(50, 50)) == (255, 0, 0), first.getpixel(at(50, 50))
        empty = first.getpixel((40, 400))
        assert first.getpixel(at(330, 200)) == empty, "not see-through"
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
        assert measure(args, kind, app, "still") < .5, "a still page costs something"


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--bin", type=Path, default=Path("target/debug/examples/floating"))
    parser.add_argument("--out", type=Path, default=Path("target/floating-web"))
    parser.add_argument("--seconds", type=int, default=5)
    parser.add_argument("--costs", action="store_true", help="only measure a still and a moving page, one after the other")
    parser.add_argument("--on", nargs="*", default=["hyprland", "sway", "x11"])
    args = parser.parse_args()
    with ProcessPoolExecutor() as pool:
        if args.costs:
            for kind in args.on:
                for state, body in (("still", STILL), ("moving", MOVING)):
                    pool.submit(costs, args, kind, state, body).result()
            sys.exit()
        for done in [pool.submit(run, args, kind) for kind in args.on]:
            print(done.exception() or "passed", flush=True)

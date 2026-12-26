#!/usr/bin/env python3
"""A game stand-in owned by the floating chat test, running only on its private display."""
import os
from pathlib import Path
import sys

import gi
gi.require_version("Gtk", "4.0")
from gi.repository import Gtk, GLib

assert Path(os.environ["XDG_RUNTIME_DIR"]).name.startswith("streamerz-float-")
Gtk.init()
game = Gtk.Window(title="Streamerz test scene")
game.set_decorated(False)
game.set_default_size(960, 640)
canvas = Gtk.DrawingArea()
game.set_child(canvas)


def draw(_, cr, w, h):
    scene = Path(sys.argv[1]).read_text()
    if scene == "busy":
        for y in range(0, h, 24):
            for x in range(0, w, 24):
                cr.set_source_rgb((x * 3 % 198) / 210, (y % 155) / 180, ((y + x) % 240) / 250)
                cr.rectangle(x, y, 24, 24)
                cr.fill()
    else:
        cr.set_source_rgb(*((.93, .93, .93) if scene == "bright" else (.05, .06, .11)))
        cr.paint()
    print("draw", scene, flush=True)


canvas.set_draw_func(draw)
click = Gtk.GestureClick()
click.connect("pressed", lambda *_: print("click", flush=True))
canvas.add_controller(click)
game.connect("notify::is-active", lambda *_: print("focus", game.is_active(), flush=True))


def refresh(*_):
    if not sys.stdin.readline():
        loop.quit()
        return False
    canvas.queue_draw()
    return True


loop = GLib.MainLoop()
GLib.io_add_watch(sys.stdin, GLib.IO_IN | GLib.IO_HUP, refresh)
game.present()
loop.run()

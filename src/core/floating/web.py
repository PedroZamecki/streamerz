"""System WebKitGTK, in a disposable process. stdin carries only public page options.
The native window handles the desktop. This view has no bridge to the application.
"""
import base64
import json
import os
import sys

try:
    import gi
    import cairo
    gi.require_version("Gtk", "3.0")
    gi.require_version("WebKit2", "4.1")
    from gi.repository import Gtk, WebKit2 as Web, Gdk, GLib
    pressure = Web.MemoryPressureSettings.new()
except (ImportError, ValueError, AttributeError):
    print("missing", flush=True)
    sys.exit(1)

pressure.set_memory_limit(512)
pressure.set_kill_threshold(1.0)
Web.WebsiteDataManager.set_memory_pressure_settings(pressure)
context = Web.WebContext(website_data_manager=Web.WebsiteDataManager.new_ephemeral(), memory_pressure_settings=pressure)
context.set_sandbox_enabled(True)
content = Web.UserContentManager()
view = Web.WebView(web_context=context, user_content_manager=content)
view.get_settings().set_hardware_acceleration_policy(Web.HardwareAccelerationPolicy.NEVER)
window = Gtk.OffscreenWindow()
window.add(view)
pending = reload_id = 0
current = {}
ready = False


def publish():
    global pending
    pending = 0
    w, h = view.get_allocated_width(), view.get_allocated_height()
    if not ready or not (1 <= w <= 1600 and 1 <= h <= 1600):
        return False
    # Drawing the view alone keeps the alpha that the offscreen window would fill.
    pixels = cairo.ImageSurface(cairo.FORMAT_ARGB32, w, h)
    view.draw(cairo.Context(pixels))
    print("@" + str(w), h, base64.b64encode(pixels.get_data()).decode("ascii"), flush=True)
    return False


def damage(*_):
    global pending
    if ready and not pending:
        # Coalesce damage. A still page has no frame clock of its own here.
        pending = GLib.timeout_add(33, publish)
    return False


def failed(*_):
    print("failed", flush=True)
    Gtk.main_quit()
    return True


def loaded(_, stage):
    global ready
    if stage == Web.LoadEvent.FINISHED:
        ready = True
        damage()


def reload():
    view.reload()
    return True


def configure(options):
    global current, ready, reload_id
    w, h = options.pop("width"), options.pop("height")
    window.resize(w, h)
    view.set_size_request(w, h)
    window.show_all()
    if current == options:
        return
    ready = False
    current = options
    view.set_is_muted(options["muted"])
    view.set_zoom_level(options["zoom"] / 100)
    view.set_background_color(Gdk.RGBA(0, 0, 0, 0) if options["transparent"] else Gdk.RGBA(1, 1, 1, 1))
    content.remove_all_style_sheets()
    content.remove_all_scripts()
    if options["css"]:
        content.add_style_sheet(Web.UserStyleSheet.new(options["css"], Web.UserContentInjectedFrames.TOP_FRAME,
                                                       Web.UserStyleLevel.USER, None, None))
    if options["script"]:
        content.add_script(Web.UserScript.new(options["script"], Web.UserContentInjectedFrames.TOP_FRAME,
                                              Web.UserScriptInjectionTime.END, None, None))
    if reload_id:
        GLib.source_remove(reload_id)
    seconds = options["reloadSeconds"]
    reload_id = GLib.timeout_add_seconds(seconds, reload) if seconds else 0
    view.load_uri(options["url"])


buffer = bytearray()


def receive(*_):
    data = os.read(0, 65536)
    if not data:
        Gtk.main_quit()
        return False
    buffer.extend(data)
    while b"\n" in buffer:
        end = buffer.index(10)
        configure(json.loads(buffer[:end]))
        del buffer[:end + 1]
    return True


view.connect("permission-request", lambda _, request: request.deny() or True)
view.connect("load-changed", loaded)
view.connect("load-failed", failed)
view.connect("web-process-terminated", failed)
view.connect("notify::is-web-process-responsive", lambda *_: None if view.get_is_web_process_responsive() else failed())
window.connect("damage-event", damage)
GLib.io_add_watch(0, GLib.IO_IN | GLib.IO_HUP, receive)
Gtk.main()

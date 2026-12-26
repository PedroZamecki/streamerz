"""Floating windows of your own. The web page is served from here."""
from functools import partial
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from threading import Thread
import time

PAGE = """<title>Gifts</title><style>body{margin:0;font:700 34px sans-serif;color:#fff;background:#6d28d9;display:grid;place-items:center;
height:100vh}</style><body>Rose x 5</body>"""


class Quiet(SimpleHTTPRequestHandler):
    def log_message(self, *_):
        pass


def windows(w):
    site = w.home / "site"
    site.mkdir()
    (site / "index.html").write_text(PAGE)
    server = ThreadingHTTPServer(("127.0.0.1", 0), partial(Quiet, directory=site))
    Thread(target=server.serve_forever, daemon=True).start()
    w.stack.callback(server.shutdown)
    w.start()
    w.observe("Start Streamerz", "Floating is in the sidebar.", "Floating")
    w.click("Floating", "An empty page says what these are and offers a new one.", "New window")
    w.click("New window", "The form asks for a name and what it shows.", "Name", role="Button")
    w.type("Name", "Gifts")
    w.click("Shows", "Chat, alerts, text, a web page and an overlay are offered.", None)
    w.begin("Pick Web page with the arrow keys", "Only what a web page needs is asked.")
    w.respond(lambda: w.desk.run("xdotool", "key", "Down", "Down", "Down", "Return"))
    w.check("Address")
    w.type("Address", f"http://127.0.0.1:{server.server_port}/")
    w.click("OK", "Gifts is in the list, and its page is in a window of its own.", "Gifts", seconds=10)
    # The hidden desktop has no accessibility bus, and WebKit says so.
    w.expected.append(r"\[WARN\] stderr: .*a11y bus.*")
    w.observe("Wait a moment", "Rose x 5 on purple.", lambda: w.ask("StreamerzFloatingChat", op="read", window="Gifts")["window"])
    time.sleep(1)
    w.click("Center", "It comes to the middle of the screen.", None)
    w.click("Lock or unlock", "Its bar goes away, and only the page is left.",
            lambda: w.ask("StreamerzFloatingChat", op="read", window="Gifts")["settings"]["locked"])
    w.click("Edit", "The same form, with what was chosen.", "Address")
    w.click("Screen and size", "Position, size and the lock shortcut.", "Lock position")
    w.click("Cancel", "Nothing changes.", lambda: not w.has("Cancel"))
    w.click("Show or hide", "The window goes away and stays in the list.",
            lambda: not w.ask("StreamerzFloatingChat", op="read", window="Gifts")["settings"]["enabled"])
    w.click("Delete", "It asks first.", "Cancel")
    w.click("Delete", "Nothing is left.", lambda: not w.has("Gifts"), role="Button")

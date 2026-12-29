#!/usr/bin/env python3
"""Exercise the window's process boundary and shared forms on DISPLAY=:99 with private settings.

Build: cargo build --profile fast --features dev-ui
Use VK_DRIVER_FILES for a software Vulkan ICD when Xvfb has no DRI3.
Every bug fixed that only shows on screen adds a step here.

On Windows itself: python -X utf8 dev/ui-smoke.py target/fast/Streamerz.exe (needs Pillow). Clicks and keys go in
through the window's own input there, so the mouse and the keyboard stay with whoever uses the computer.
"""
import sys
sys.path.append(sys.path.pop(0))  # dev/locale.py would hide the standard module
import locale
from pathlib import Path
sys.path.insert(0, str(Path(__file__).resolve().parent))
import harness as smoke
import argparse
import ctypes
import json
import os
import re
import shutil
import struct
import subprocess
import tempfile
import time
import uuid
from concurrent.futures import ThreadPoolExecutor


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", nargs="?", type=Path, default=Path("target/fast/Streamerz"))
    parser.add_argument("--out", type=Path, default=Path("target/ui-smoke"))
    parser.add_argument("--theme", choices=("dark", "light"), default="dark")
    parser.add_argument("--locale", default="en_US", help="Another language runs only the layout checks (nothing cut off, dialogs reopen)")
    parser.add_argument("--page", help="Limit layout-only checks to one page")
    parser.add_argument("--layout-only", action="store_true", help="Check page and dialog layouts without the mutation tests")
    parser.add_argument("--wine", action="store_true", help="Run a Windows executable in a dedicated Wine prefix")
    parser.add_argument("--wine-bin", default="wine", help="Wine executable to run a Windows build with")
    parser.add_argument("--wine-prefix", type=Path, default=Path("target/ui-wine"))
    parser.add_argument("--own-input", action="store_true", default=os.name == "nt", help="Click and type through the window's own input, not the desktop's")
    args = parser.parse_args()
    on_windows = os.name == "nt"
    windows_build = args.wine or on_windows
    if args.page and not args.layout_only:
        parser.error("--page requires --layout-only")
    out = args.out.resolve()
    out.mkdir(parents=True, exist_ok=True)
    smoke.PORT = int(os.environ.get("STREAMERZ_SMOKE_PORT", "8098"))
    smoke.require_free_port(smoke.PORT)
    name = "Streamerz UI test " + uuid.uuid4().hex
    with tempfile.TemporaryDirectory(prefix="streamerz-ui-source-", ignore_cleanup_errors=on_windows) as source:
        config = Path(source) / "streamerz"
        config.mkdir()
        # The fixture deliberately has a non-default name, so the handshake also verifies --config.
        (config / "fixture.json").write_text(json.dumps({
            "start_hidden": False,
            "locale": args.locale,
            "theme": args.theme,
            # Streamerz's own colours whatever the desktop's theme (dev/theme-check.py covers following it).
            "desktop_colors": False,
            "updates": "ignore",
            "instance_name": name,
            "websockets": {"port": smoke.PORT},
            # Ask AI talks to a pretend agent: the real app, broker and tools, and no provider.
            "aiAssistant": {"defaultAgent": "custom:pretend", "sounds": False, "customAgents": [
                {"id": "pretend", "name": "Pretend",
                 "command": sys.executable if on_windows else str(Path(__file__).resolve().with_name("pretend-agent.py")),
                 "args": ["-X", "utf8", str(Path(__file__).resolve().with_name("pretend-agent.py"))] if on_windows else []}]},
            "action_groups": {
                "BrokenOverlay": {
                    "store": "broken-overlay",
                    "files": [{"name": "index.html", "size": 0}],
                    "variables": [
                        {"name": "volume", "label": "High slider", "kind": "slider", "default": 250, "min": 200, "max": 400, "step": 10},
                        {"name": "bad", "label": "Broken option", "kind": "non_existent_widget", "default": "x"}
                    ]
                }
            }
        }))
        env = dict(os.environ, DISPLAY=os.environ.get("DISPLAY", ":99"), XDG_CONFIG_HOME=source, STREAMERZ_DEV="1", STREAMERZ_DEV_PORT=str(smoke.PORT))
        env.pop("WAYLAND_DISPLAY", None)
        # Mouse Click's form as Wayland has it, with its note and button.
        env["XDG_SESSION_TYPE"] = "wayland"
        if on_windows:
            # Its settings, logs and pictures stay in the test's folder, away from an installed Streamerz.
            env.update(APPDATA=source, LOCALAPPDATA=source)
        if args.wine:
            # Upstream Wine stubs the DirectComposition swap chain, so GPUI draws without it under Wine.
            env.update(WINEPREFIX=str(args.wine_prefix.resolve()), WINEDEBUG="-all", WINEDLLOVERRIDES="mscoree,mshtml=;", GPUI_DISABLE_DIRECT_COMPOSITION="1")
        def native_path(path):
            return "Z:" + str(Path(path).resolve()).replace("/", chr(92)) if args.wine else str(path)
        def here(path):
            # The other way: a file the Windows program names, where Wine keeps it.
            if not args.wine:
                return Path(path)
            drive, _, rest = path.removeprefix(chr(92) * 2 + "?" + chr(92)).replace(chr(92), "/").partition(":/")
            return (Path("/") if drive.lower() == "z" else args.wine_prefix.resolve() / f"drive_{drive.lower()}") / rest
        # The backend launches its renderer again from this path. A concurrent development build
        # may replace target/fast/Streamerz, so keep this test's executable reachable until it ends.
        binary = Path(source) / ("Streamerz.exe" if windows_build else "Streamerz")
        try:
            os.link(args.binary.resolve(), binary)
        except OSError:
            shutil.copy2(args.binary.resolve(), binary)
        ws = None
        with (out / "runtime.log").open("w") as log:
            app = subprocess.Popen(([args.wine_bin] if args.wine else []) + [str(binary), "--config", native_path(config / "fixture.json")], env=env, stdout=log, stderr=log)
            try:
                deadline = time.monotonic() + 30
                while time.monotonic() < deadline:
                    if app.poll() is not None:
                        raise RuntimeError(f"backend exited: {app.returncode}")
                    try:
                        ws = smoke.Ws(expected_name=name)
                        break
                    except OSError:
                        time.sleep(.1)
                if ws is None:
                    raise RuntimeError("no isolated backend")
                def ui(command):
                    reply = ws.ask({"request": "StreamerzUi", "id": "ui-test", "do": command})
                    if reply.get("status") != "ok":
                        raise RuntimeError(reply)
                    return reply.get("result", "")
                def load_page(name):
                    result = ui("page " + name)
                    assert result == "ok", (name, result)
                    deadline = time.monotonic() + 10
                    while ui("pageready") != "true":
                        if time.monotonic() >= deadline: raise RuntimeError(f"page did not load: {name}")
                        time.sleep(.05)
                def at_rest(name):
                    # A page nobody touches draws nothing: a timer or a read that redraws it would cost CPU all day.
                    # The caret of a field blinks for 5 seconds, so that long is allowed.
                    before, tries = ui("frames"), 0
                    while True:
                        time.sleep(.5)
                        now = ui("frames")
                        if now == before:
                            return
                        before, tries = now, tries + 1
                        assert tries < 14, f"{name} goes on drawing with nothing to show"
                def hands(*parts):
                    if not args.own_input:
                        subprocess.run(["xdotool", *parts], env=env, check=True)
                        return
                    parts = list(parts)
                    while parts:
                        do = parts.pop(0)
                        if do == "windowfocus":
                            parts.pop(0)
                        elif do == "mousemove":
                            x, y, count = parts.pop(0), parts.pop(0), "1"
                            assert parts.pop(0) == "click"
                            if parts[0] == "--repeat":
                                count, parts = parts[1], parts[2:]
                            assert ui(f"click {x} {y} {parts.pop(0)} {count}") == "ok"
                        elif do == "key":
                            for key in parts:
                                assert ui("key " + {"Return": "enter"}.get(key, key).lower().replace("+", "-")) == "ok", key
                            return
                        elif do == "type":
                            assert ui("type " + parts[-1]) == "ok"
                            return
                        else:
                            raise RuntimeError(f"no such input: {do}")
                def click(label, occurrence=0, role=None, button=1, count=1, min_height=0, stated=False):
                    deadline = time.monotonic() + 10
                    while time.monotonic() < deadline:
                        found = json.loads(ui("bounds " + label))
                        # stated: a tab that also says its state ("TikTok, Not set up").
                        matches = [entry for entry in found if (entry["label"] == label or stated and entry["label"].startswith(label + ", ")) and entry.get("enabled", True) and (role is None or role in entry["role"]) and entry["h"] >= min_height]
                        if len(matches) > occurrence:
                            entry = matches[occurrence]
                            # A form can recenter after a reply or validation message. Use the current
                            # rendered bounds rather than clicking where its footer was a frame ago.
                            time.sleep(.2)
                            current = json.loads(ui("bounds " + label))
                            if not any(all(candidate.get(key) == entry.get(key) for key in ("path", "x", "y", "w", "h", "enabled")) for candidate in current):
                                continue
                            x, y = round(entry["x"] + entry["w"] / 2), round(entry["y"] + entry["h"] / 2)
                            print(f"click {label}: {entry['role']} at {x},{y}", flush=True)
                            hands("mousemove", str(x), str(y), "click", "--repeat", str(count), str(button))
                            if label in ("Add", "Edit", "Cancel", "Save", "OK", "Edit JSON"):
                                time.sleep(.3)
                            if label in (strings["dialogs.cancel"], strings["dialogs.close"]):
                                path = entry.get("path")
                                while path and any(e.get("path") == path for e in json.loads(ui("bounds " + label))):
                                    if time.monotonic() >= deadline:
                                        raise RuntimeError(f"{label} did not close its dialog")
                                    time.sleep(.05)
                            return
                    (out / "lookup-failure.json").write_text(ui("bounds "))
                    ui("shot " + native_path(out / "lookup-failure.png"))
                    raise RuntimeError(f"no control {label}: {found}")
                def type_value(label, value):
                    hands("windowfocus", window)
                    if label == "Search" and not args.own_input:
                        print(ui("windows"), subprocess.check_output(["xdotool", "getwindowgeometry", "--shell", window], env=env, text=True), flush=True)
                    click(label, role="TextInput")
                    if label == "Search":
                        shot("search-focused")
                        print("page after focus:", ui("currentpage"), flush=True)
                    hands("key", "ctrl+a", "BackSpace")
                    if value:
                        hands("type", "--clearmodifiers", value)
                def get(kind, name):
                    deadline = time.monotonic() + 10
                    while time.monotonic() < deadline:
                        reply = ws.ask({"request": "StreamerzGet", "what": kind, "itemId": "", "name": name, "id": "read"})
                        if reply.get("status") == "ok": return reply["item"]
                        time.sleep(.05)
                    shot("save-failure")
                    print(ws.ask({"request":"StreamerzGet", "what":kind, "itemId":"", "id":"failed-read"}), flush=True)
                    raise RuntimeError(f"the form did not save {kind} {name}")
                def wait_saved(kind, name):
                    item = get(kind, name)
                    deadline = time.monotonic() + 10
                    while any("cancel-form" in e.get("path", "") for e in json.loads(ui("bounds "))):
                        if time.monotonic() >= deadline:
                            raise RuntimeError("saved form did not close")
                        time.sleep(.05)
                    return item
                def shot(stem):
                    path = out / (stem + ".png")
                    result = ui("shot " + native_path(path))
                    if not result.startswith("saved "):
                        raise RuntimeError(result)
                    (out / (stem + ".txt")).write_text(ui("tree"))
                    size = struct.unpack(">II", path.read_bytes()[16:24])
                    return tuple(round(side / scale) for side in size)
                def children():
                    if windows_build:
                        try:
                            response = ws.ask({"request":"StreamerzUi", "id":"renderer-process", "do":"process"})
                        except (TimeoutError, OSError):
                            # A request sent as the renderer closes is never answered: the renderer is gone.
                            return []
                        value = response.get("result", "")
                        return [int(value)] if response.get("status") == "ok" and value.isdigit() else []
                    result = []
                    for task in Path(f"/proc/{app.pid}/task").iterdir():
                        try:
                            for child in (task / "children").read_text().split():
                                if b"--frontend" in Path(f"/proc/{child}/cmdline").read_bytes():
                                    result.append(int(child))
                        except (FileNotFoundError, OSError):
                            pass
                    return list(dict.fromkeys(result))
                def native_window(renderer):
                    if on_windows:
                        return ""
                    if not args.wine:
                        deadline = time.monotonic() + 10
                        while time.monotonic() < deadline:
                            found = subprocess.run(["xdotool", "search", "--onlyvisible", "--pid", str(renderer)], env=env, text=True, capture_output=True)
                            lines = [line for line in found.stdout.splitlines() if line.strip()]
                            if found.returncode == 0 and lines:
                                return lines[0]
                            time.sleep(.05)
                        raise RuntimeError(f"no visible native window for pid {renderer}")
                    candidates = subprocess.check_output(["xdotool", "search", "--onlyvisible", "--name", "Streamerz"], env=env, text=True).splitlines()
                    usable = []
                    for candidate in candidates:
                        geometry = subprocess.check_output(["xdotool", "getwindowgeometry", "--shell", candidate], env=env, text=True)
                        if re.search(r"^WIDTH=(\d+)$", geometry, re.M) and int(re.search(r"^WIDTH=(\d+)$", geometry, re.M)[1]) >= 450:
                            usable.append(candidate)
                    if len(usable) != 1: raise RuntimeError(f"ambiguous test window: {usable}")
                    return usable[0]
                def resize(width, height):
                    if windows_build:
                        # Windows has no tool for it, and Wine on a bare Xvfb never reports X resizes to the app, so ask the app itself.
                        assert ui(f"resize {width} {height}") == "ok"
                        time.sleep(.3)
                        # No window on Windows is taller than its screen, where the hidden display has room to spare.
                        fits = not on_windows or height <= ctypes.windll.user32.GetSystemMetrics(1) / scale - 40
                        assert (f" {width}x{height} " if fits else f" {width}x") in ui("windows"), ui("windows")
                        return
                    subprocess.run(["xdotool", "windowsize", "--sync", window, str(width), str(height)], env=env, check=True)
                    if args.wine:
                        # Wine's X window includes native decorations; the app shot contains only its client.
                        bounds = re.search(r" at (-?\d+),(-?\d+) (\d+)x(\d+) shown", ui("windows"))
                        if not bounds: raise RuntimeError("missing client bounds")
                        actual_width, actual_height = int(bounds[3]), int(bounds[4])
                        if (actual_width, actual_height) != (width, height):
                            subprocess.run(["xdotool", "windowsize", "--sync", window, str(2 * width - actual_width), str(2 * height - actual_height)], env=env, check=True)
                deadline = time.monotonic() + 20
                while not children() and time.monotonic() < deadline:
                    time.sleep(.1)
                renderers = children()
                assert len(renderers) == 1, renderers
                renderer = renderers[0]
                ui("windows")
                (out / "renderer.txt").write_text(ui("renderer"))
                window = native_window(renderer)
                # Pictures come in the screen's pixels, everything else in the window's.
                # A program that isn't DPI-aware is told 96 whatever the screen's scaling is.
                if on_windows:
                    ctypes.windll.user32.SetProcessDPIAware()
                scale = ctypes.windll.user32.GetDpiForSystem() / 96 if on_windows else 1
                strings = json.loads((Path(__file__).resolve().parent.parent / "assets" / "locales" / f"{args.locale}.json").read_text())
                def no_overflow(where):
                    # Nothing on screen is pushed past its dialog, card or window (a button row too long for a
                    # dialog in Portuguese once was).
                    found = json.loads(ui("overflow"))
                    if found:
                        shot(f"overflow-{where}")
                        raise AssertionError(f"cut off on {where}: {found}")
                def footer_close():
                    close = strings["dialogs.close"]
                    return [e for e in json.loads(ui("bounds " + close)) if e["label"] == close and e["w"] > 30]
                def close_dialog(name):
                    # It centres itself again as its content comes: its button is clicked once it stands still.
                    deadline, before = time.monotonic() + 10, None
                    while (now := footer_close()) and time.monotonic() < deadline:
                        if now == before:
                            entry = now[0]
                            hands("mousemove", str(round(entry["x"] + entry["w"] / 2)), str(round(entry["y"] + entry["h"] / 2)), "click", "1")
                        before = None if now == before else now
                        time.sleep(.2)
                    assert not footer_close(), f"Close left {name} open"
                def open_action_layout():
                    # An open action with a trigger and a sub-action shows every row of buttons under its
                    # lists: `overflow` fails on one too narrow for its words.
                    def ask(request, **values):
                        reply = ws.ask(dict(values, request=request, id="layout-open"))
                        assert reply["status"] == "ok", reply
                        return reply
                    action = ask("StreamerzEditEntity", kind="act:action_add", changes=[{"field": 0, "value": "Open action"}])["saved"]
                    for kind, code in (("act:trigger_add", "101"), ("act:sub_add", "99900")):
                        form = ask("StreamerzEntityForm", kind=kind, actionId=action, code=code, anchor="")
                        ask("StreamerzEditEntity", kind=form["kind"], changes=[])
                    for width, height in ((1280, 900), (1100, 800), (540, 700)):
                        resize(width, height)
                        load_page("Actions")
                        click("Open action")
                        deadline = time.monotonic() + 10
                        while not json.loads(ui("bounds " + strings["actions.triggers_heading"] + ": ")):
                            assert time.monotonic() < deadline, "the action did not open"
                            time.sleep(.05)
                        # Off the row, so its tooltip isn't measured: the page's right margin.
                        left, top, across, down = (float(n) for n in re.search(r" at (-?[\d.]+),(-?[\d.]+) ([\d.]+)x([\d.]+) shown", ui("windows")).groups())
                        hands("mousemove", str(round(left + across - 5)), str(round(top + down / 2)), "click", "1")
                        time.sleep(.3)
                        no_overflow(f"action-open-{width}")
                        shot(f"action-open-{width}")
                    ask("StreamerzCoreAction", domain="actions", action="action_delete", itemId=action)
                def help_layout(width):
                    # A help dialog's header in any language: the hotkey trigger has the longest requirements, and
                    # none of it is cut off.
                    def ask(request, **values):
                        reply = ws.ask(dict(values, request=request, id="layout-help"))
                        assert reply["status"] == "ok", reply
                        return reply
                    action = ask("StreamerzEditEntity", kind="act:action_add", changes=[{"field": 0, "value": "Help action"}])["saved"]
                    form = ask("StreamerzEntityForm", kind="act:trigger_add", actionId=action, code="16001", anchor="")
                    trigger = ask("StreamerzEditEntity", kind=form["kind"], changes=[])["saved"]
                    load_page("Actions")
                    ask("StreamerzCoreAction", domain="actions", action="trigger_help", itemId=trigger, actionId=action)
                    deadline = time.monotonic() + 10
                    while not [e for e in json.loads(ui("bounds ")) if "prompt-meta" in e.get("path", "")]:
                        assert time.monotonic() < deadline, "the help dialog did not open"
                        time.sleep(.05)
                    time.sleep(.4)
                    no_overflow(f"help-{width}")
                    shot(f"help-{width}")
                    click("OK")
                    ask("StreamerzCoreAction", domain="actions", action="action_delete", itemId=action)
                def layout_pass():
                    for page in ("Accounts", "Commands", "Timers", "Files", "Stream Apps", "Servers", "Queues", "Globals", "History", "Backups", "Crashes", "Plugins", "Overlays", "Faces", "Sounds", "Log", "Settings", "Addons", "MCP", "Groups", "Integrations", "Community", "Moderation", "Polls", "Rewards", "Stream", "Chat", "Actions", "Templates", "Quick Configure"):
                        if args.page and page.casefold() != args.page.casefold():
                            continue
                        for width, height in ((1100, 800), (540, 700)):
                            resize(width, height)
                            load_page(page)
                            no_overflow(f"{page}-{width}")
                            if page == "Chat":
                                elements = json.loads(ui("bounds "))
                                labels = {e["label"] for e in elements}
                                assert strings["chat.message_all_btn"].strip() not in labels
                                assert strings["chat.show"] not in labels
                                title, help_text = (strings[key] for key in ("chat.no_connection", "chat.connect_help"))
                                centers = [e["x"] + e["w"] / 2 for e in elements if e["label"] in (title, help_text)]
                                assert title in labels and help_text in labels, labels
                                actions = [e for e in elements if "chat-accounts-" in e.get("path", "") or "chat-setup-" in e.get("path", "")]
                                assert actions, "Empty chat needs setup actions"
                                middle = (min(e["x"] for e in actions) + max(e["x"] + e["w"] for e in actions)) / 2
                                assert all(abs(x - middle) < 3 for x in centers), (centers, middle)
                            if page == "Commands" and args.locale == "en_US":
                                headers = sorted((e for e in json.loads(ui("bounds ")) if "ColumnHeader" in e["role"]), key=lambda e: e["x"])
                                assert headers, "Commands table headers missing"
                                expected_w = width - (176 if width >= 700 else 52) - 32
                                span = headers[-1]["x"] + headers[-1]["w"] - headers[0]["x"]
                                assert abs(span - expected_w) <= 2, (width, expected_w, span, headers)
                            if page == "Moderation" and args.locale == "en_US":
                                # The Kick buttons were clipped when many list sections shared a page. Nobody is logged in here,
                                # so the one section shown offers Accounts instead of buttons that can't work.
                                first = "Log in to Twitch in Accounts to use this."
                                deadline = time.monotonic() + 5
                                while True:
                                    visible = [entry for entry in json.loads(ui("bounds " + first))
                                               if entry.get("label") == first]
                                    if len(visible) == 1 or time.monotonic() >= deadline:
                                        break
                                    time.sleep(.05)
                                if len(visible) != 1:
                                    shot(f"moderation-action-missing-{width}")
                                assert len(visible) == 1, f"Moderation should show one section at {width}px: {visible}"
                            if page == "Queues" and args.locale == "en_US":
                                # A table is as tall as its rows: Pending follows the queues, not half a page below.
                                marks = {entry["label"]: entry for label in ("Default", "Pending") for entry in json.loads(ui("bounds " + label)) if entry.get("label") == label}
                                assert {"Default", "Pending"} <= marks.keys(), marks
                                assert marks["Pending"]["y"] - marks["Default"]["y"] < 200, f"blank room between the Queues sections: {marks}"
                            if page == "Sounds":
                                # Check Voices and Find voices tabs (layout at wide/narrow + interactive filter & download confirmation).
                                click(strings["sounds.show.voices"], role="Tab")
                                time.sleep(.25)
                                no_overflow(f"Sounds-Voices-{width}")
                                click(strings["sounds.show.find_voices"], role="Tab")
                                time.sleep(.25)
                                no_overflow(f"Sounds-FindVoices-{width}")
                                if width == 1100 and args.locale == "en_US":
                                    assert any(e.get("label") == "Lessac" for e in json.loads(ui("bounds Lessac"))), "Find voices catalog missing Lessac"
                                    click(strings["voices.filter_commercial"], role="Button")
                                    time.sleep(.25)
                                    assert not any(e.get("label") == "Lessac" for e in json.loads(ui("bounds Lessac"))), "Commercial filter did not hide non-commercial Lessac"
                                    click(strings["voices.filter_commercial"], role="Button")
                                    time.sleep(.25)
                                    click("Lessac", role="Cell")
                                    time.sleep(.15)
                                    click(strings["voices.download"], role="Button")
                                    time.sleep(.25)
                                    no_overflow("Sounds-DownloadConfirm")
                                    tree = ui("tree")
                                    assert "Blizzard 2013" in tree and "Non-commercial" in tree, f"Download confirm missing per-row license details: {tree}"
                                    click(strings["dialogs.cancel"], role="Button")
                                    time.sleep(.15)
                                click(strings["sounds.show.playing"], role="Tab")
                                time.sleep(.15)
                            if args.layout_only or args.locale != "en_US" or page == "Accounts":
                                assert shot(f"{page.lower().replace(' ', '_')}-{width}") == (width, height)
                            if page == "Actions":
                                help_layout(width)
                            if page == "Actions" and args.layout_only:
                                if width == 1100:
                                    added = ws.ask({"request": "StreamerzEditEntity", "kind": "act:action_add", "changes": [{"field": 0, "value": "Kick smoke"}], "id": "kick-add"})
                                    assert added["status"] == "ok", added
                                    action = added["saved"]
                                # The dev form command uses the shared form on a sections page.
                                load_page("Accounts")
                                for form, code, key in (("trigger_add", "35011", "limits.follow"), ("sub_add", "35033", "limits.tag")):
                                    model = ws.ask({"request": "StreamerzEntityForm", "kind": "act:" + form, "actionId": action, "code": code, "id": "kick-form"})
                                    assert strings[key] in model["notes"], model
                                    assert ui("form " + model["kind"]) == "ok"
                                    deadline = time.monotonic() + 10
                                    while not any("cancel-form" in e.get("path", "") for e in json.loads(ui("bounds "))):
                                        if time.monotonic() >= deadline:
                                            raise RuntimeError("Kick form did not open")
                                        time.sleep(.05)
                                    no_overflow(f"kick-{code}-{width}")
                                    shot(f"kick-{code}-{width}")
                                    click(strings["dialogs.cancel"])
                                # A key and a mouse button are picked, and the form says how they are caught here.
                                for code, widget in (("16001", "parts"), ("16002", "pick")):
                                    model = ws.ask({"request": "StreamerzEntityForm", "kind": "act:trigger_add", "actionId": action, "code": code, "id": "input-form"})
                                    assert model["fields"][0]["widget"]["kind"] == widget and model["fields"][1]["note"], model
                                    assert ui("form " + model["kind"]) == "ok"
                                    deadline = time.monotonic() + 10
                                    while not any("cancel-form" in e.get("path", "") for e in json.loads(ui("bounds "))):
                                        if time.monotonic() >= deadline:
                                            raise RuntimeError("input form did not open")
                                        time.sleep(.05)
                                    no_overflow(f"input-{code}-{width}")
                                    shot(f"input-{code}-{width}")
                                    click(strings["dialogs.cancel"])
                            if page == "Accounts":
                                click("Kick", stated=True)
                                time.sleep(.3)
                                no_overflow(f"kick-{width}")
                                shot(f"kick-{width}")
                                assert ui("form account_kick") == "ok"
                                deadline = time.monotonic() + 10
                                while not any("cancel-form" in e.get("path", "") for e in json.loads(ui("bounds "))):
                                    if time.monotonic() >= deadline:
                                        raise RuntimeError("Kick Advanced did not open")
                                    time.sleep(.05)
                                no_overflow(f"kick-advanced-{width}")
                                shot(f"kick-advanced-{width}")
                                click(strings["dialogs.cancel"])
                            if page == "Commands" and args.locale == "en_US" and width == 540:
                                resize(1100, 800)
                                headers = sorted((e for e in json.loads(ui("bounds ")) if "ColumnHeader" in e["role"]), key=lambda e: e["x"])
                                assert headers, "Commands table headers missing after grow"
                                span = headers[-1]["x"] + headers[-1]["w"] - headers[0]["x"]
                                assert abs(span - 892) <= 2, (span, headers)
                            if page == "Overlays":
                                click(strings["overlays.btn.examples"])
                                deadline = time.monotonic() + 10
                                while not footer_close() and time.monotonic() < deadline:
                                    time.sleep(.05)
                                assert footer_close(), f"the Examples dialog did not open at {width}px"
                                time.sleep(.3)
                                no_overflow(f"examples-{width}")
                                add_label = strings["overlays.examples.add"]
                                obs_label = strings["overlays.btn.add_to_obs"]
                                add_btns = [e for e in json.loads(ui("bounds " + add_label)) if e["label"] == add_label and "Button" in e["role"]]
                                obs_btns = [e for e in json.loads(ui("bounds " + obs_label)) if e["label"] == obs_label and "Button" in e["role"]]
                                close_btn = footer_close()[0]
                                assert len(add_btns) == 1 and len(obs_btns) == 1, (add_btns, obs_btns)
                                assert add_btns[0]["w"] > 40 and obs_btns[0]["w"] > 40, (add_btns[0], obs_btns[0])
                                # One line where the three fit whole; a narrow window wraps them rather than cut one.
                                if width == 1100:
                                    assert abs(add_btns[0]["y"] - obs_btns[0]["y"]) < 4, (add_btns[0], obs_btns[0])
                                assert add_btns[0]["y"] + add_btns[0]["h"] < close_btn["y"], (add_btns[0], close_btn)
                                shot(f"examples-{width}")
                                if width in (540, 1100):
                                    search_hint = strings["lists.search"]
                                    click(search_hint, occurrence=-1, role="TextInput")
                                    hands("windowfocus", window)
                                    night_market = strings["overlays.example.theme-night-market.name"]
                                    hands("type", "--clearmodifiers", night_market)
                                    time.sleep(.5)
                                    click(night_market)
                                    time.sleep(.4)
                                    no_overflow(f"examples-set-{width}")
                                    shot(f"examples-set-{width}")
                                    click(search_hint, occurrence=-1, role="TextInput")
                                    hands("key", "ctrl+a", "BackSpace")
                                    time.sleep(.2)
                                if width == 1100:
                                    search_hint = strings["lists.search"]
                                    search_boxes = [e for e in json.loads(ui("bounds " + search_hint)) if e["label"] == search_hint and "TextInput" in e["role"]]
                                    assert search_boxes, "Examples dialog search box missing"
                                    click(search_hint, occurrence=len(search_boxes) - 1, role="TextInput")
                                    hands("windowfocus", window)
                                    hands("type", "--clearmodifiers", "Spotify")
                                    time.sleep(.2)
                                    assert any("Now playing" in e.get("label", "") or "Tocando agora" in e.get("label", "") for e in json.loads(ui("bounds "))), "Examples search did not filter to Now playing"
                                    hands("key", "ctrl+a", "BackSpace")
                                    time.sleep(.2)
                                entry = footer_close()[0]
                                hands("mousemove", str(round(entry["x"] + entry["w"] / 2)), str(round(entry["y"] + entry["h"] / 2)), "click", "1")
                                deadline = time.monotonic() + 10
                                while footer_close() and time.monotonic() < deadline:
                                    time.sleep(.05)
                                assert not footer_close(), "Close left the Examples dialog open"
                            if page == "Stream":
                                # Open real core forms without connecting accounts or starting a live.
                                for kind in ("stream_info.twitch", "stream_info.youtube", "stream_youtube_create"):
                                    assert ui("form " + kind) == "ok"
                                    deadline = time.monotonic() + 10
                                    while not any("cancel-form" in e.get("path", "") for e in json.loads(ui("bounds "))):
                                        if time.monotonic() >= deadline:
                                            raise RuntimeError(f"the {kind} form did not open")
                                        time.sleep(.05)
                                    no_overflow(f"{kind}-{width}")
                                    shot(f"{kind}-{width}")
                                    click(strings["dialogs.cancel"])
                            if page == "Moderation":
                                model = ws.ask({"request": "StreamerzCoreView", "domain": "moderation", "id": "moderation-sections"})
                                assert model["status"] == "ok", model
                                options = model["tabs"]["options"]
                                def select_section(option):
                                    # Its platform first, then the section, when the platform has several.
                                    click(next(group["label"] for group in model["tabs"]["groups"] if group["id"] == option["group"]), role="Tab")
                                    if sum(other["group"] == option["group"] for other in options) > 1:
                                        click(option["label"], role="Tab")
                                    deadline = time.monotonic() + 10
                                    while ui("pageready") != "true" or ui("visiblelists") != option["id"]:
                                        if time.monotonic() >= deadline:
                                            shot(f"section-not-ready-{option['id']}-{width}")
                                            raise AssertionError(f"Moderation section did not load: {option['id']}")
                                        time.sleep(.05)
                                for option in options:
                                    select_section(option)
                                    no_overflow(f"{option['id']}-{width}")
                                    assert shot(f"{option['id']}-{width}") == (width, height)
                                select_section(options[0])
                        if page == "Actions":
                            open_action_layout()
                    if args.page:
                        return
                    # Every linked action must remain reachable, including beyond the first row.
                    action_names = [f"Layout action {number} with a longer name" for number in range(1, 4)]
                    layout_actions = []
                    for action_name in action_names:
                        created = ws.ask({"request":"StreamerzEditEntity", "kind":"act:action_add", "changes":[{"field":0,"value":action_name}], "id":"layout-action"})
                        assert created["status"] == "ok", created
                        layout_actions.append(created["saved"])
                    for page in ("Commands", "Timers"):
                        if page == "Timers":
                            default = ws.ask({"request":"StreamerzEntityForm", "kind":"timer", "id":"localized-timer"})
                            assert default["item"]["name"] == strings["automation.timer_new_name"], default
                        for width, height in ((1100, 800), (540, 700)):
                            resize(width, height)
                            load_page(page)
                            click(strings["btn.add"])
                            deadline = time.monotonic() + 10
                            while not any("cancel-form" in e.get("path", "") for e in json.loads(ui("bounds "))):
                                if time.monotonic() >= deadline:
                                    raise RuntimeError(f"the {page} form did not open")
                                time.sleep(.05)
                            no_overflow(f"{page}-form-{width}")
                            if page == "Timers":
                                for action_name in action_names:
                                    assert any("CheckBox" in entry["role"] for entry in json.loads(ui("bounds " + action_name))), action_name
                            shot(f"{page.lower()}-form-{width}")
                            click(strings["dialogs.cancel"])
                    for action_id in layout_actions:
                        removed = ws.ask({"request":"StreamerzCoreAction", "domain":"actions", "action":"action_delete", "itemId":action_id,"id":"layout-cleanup"})
                        assert removed["status"] == "ok", removed
                    # TikTok's setup dialog: it fits in both of its modes, and it opens again after its footer's
                    # Close (that Close once skipped the dialog's cancel, and the page never opened it again).
                    resize(1100, 1000)
                    load_page("Accounts")
                    click("TikTok", stated=True)
                    for attempt in range(2):
                        resize(1100 if attempt == 0 else 640, 1000 if attempt == 0 else 900)
                        click(strings["btn.set_up"])
                        deadline = time.monotonic() + 10
                        while not footer_close() and time.monotonic() < deadline:
                            time.sleep(.05)
                        assert footer_close(), f"the TikTok dialog did not open (attempt {attempt + 1})"
                        time.sleep(.4)
                        no_overflow(f"tiktok-dialog-{attempt}")
                        shot(f"tiktok-dialog-{attempt}")
                        toggle = "accounts.tiktok_sending.simple_mode" if attempt else "accounts.tiktok_sending.advanced_mode"
                        click(strings[toggle])
                        time.sleep(.4)
                        no_overflow(f"tiktok-dialog-{attempt}-toggled")
                        shot(f"tiktok-dialog-{attempt}-toggled")
                        close_dialog("the TikTok dialog")
                    # A dialog whose model has no title takes its button's (Chat settings once had an empty header).
                    load_page("Chat")
                    label = strings["chat.options"]
                    click(label)
                    deadline = time.monotonic() + 10
                    while not footer_close() and time.monotonic() < deadline:
                        time.sleep(.05)
                    titles = [e for e in json.loads(ui("bounds " + label)) if e["label"] == label and "dialog-title" in e.get("path", "")]
                    assert titles, "the Chat settings dialog has no title"
                    close_dialog("the Chat settings dialog")
                    action = ws.ask({"request": "StreamerzSave", "what": "action", "id": "chat-quick-fixture",
                                     "item": {"id": "chat-quick-fixture", "name": "Quick action fixture", "enabled": True, "chatQuickGlobal": True}})
                    assert action["status"] == "ok", action
                    for width, height in ((1100, 800), (540, 700)):
                        resize(width, height)
                        load_page("Chat")
                        click(strings["chat.quick_actions"])
                        deadline = time.monotonic() + 5
                        while "Quick action fixture" not in ui("tree"):
                            if time.monotonic() > deadline:
                                shot("chat-quick-actions-missing")
                                raise AssertionError("the quick actions did not open")
                            time.sleep(.05)
                        assert shot(f"chat-quick-actions-{width}") == (width, height)
                        hands("key", "Escape")
                    gone = ws.ask({"request": "StreamerzDelete", "what": "action", "itemId": "chat-quick-fixture", "id": "quick-fixture-delete"})
                    assert gone["status"] == "ok", gone
                layout_pass()
                if args.layout_only or args.locale != "en_US":
                    print(f"ok: {args.theme} layout in {args.locale}", flush=True)
                    return
                for page in ("Commands", "Timers", "Files", "Stream Apps", "Servers"):
                    for width, height in ((1100, 800), (540, 700)):
                        resize(width, height)
                        page_name = page
                        load_page(page_name)
                        stem = f"{page.lower().replace(' ', '_')}-{width}"
                        assert shot(stem) == (width, height)
                        from PIL import Image
                        with Image.open(out / (stem + ".png")) as captured:
                            red, green, blue = captured.convert("RGB").getpixel((captured.width - 3, captured.height // 2))
                            assert (min(red, green, blue) > 200) if args.theme == "light" else (max(red, green, blue) < 80), (args.theme, red, green, blue)
                    at_rest(page)
                # Pages built on the core's table and section models: each loads, draws and keeps its window size.
                for page in ("Queues", "Globals", "History", "Backups", "Crashes", "Plugins", "Overlays", "Faces", "Log", "Settings", "Addons", "MCP", "Groups", "Integrations", "Community", "Moderation", "Polls", "Rewards", "Stream", "Chat", "Actions", "Templates", "Quick Configure"):
                    for width, height in ((1100, 800), (540, 700)):
                        resize(width, height)
                        load_page(page)
                        assert shot(f"{page.lower()}-{width}") == (width, height), page
                    at_rest(page)
                # Provider settings open independently, including after returning from a dialog.
                resize(1100, 800)
                load_page("Integrations")
                click("Donations & alerts")
                for service in ("Streamlabs", "StreamElements"):
                    type_value("Search integrations", service)
                    click("Set up")
                    shot(service.lower() + "-setup")
                    click("Save and connect")
                    # Empty tokens are rejected without closing the form or opening a browser.
                    click("Cancel")
                type_value("Search integrations", "")
                click("Webhooks")
                click("Copy URL")
                load_page("MCP")
                click("Agents")
                click("MCP Server")
                # The tab before stays on screen until the picked one is read.
                deadline = time.monotonic() + 10
                while not any(entry["label"] == "Port" for entry in json.loads(ui("bounds Port"))):
                    assert time.monotonic() < deadline, "MCP port field"
                    time.sleep(.05)
                click("Assistant")
                # Command Palette opens via Ctrl+K even without a focused text input and closes on Escape.
                hands("windowfocus", window, "key", "ctrl+k")
                deadline = time.monotonic() + 5
                while not [e for e in json.loads(ui("bounds Search commands")) if e["label"] == "Search commands"] and time.monotonic() < deadline:
                    time.sleep(.05)
                assert any(e["label"] == "Search commands" for e in json.loads(ui("bounds Search commands"))), "Command palette did not open on Ctrl+K"
                hands("key", "Escape")
                time.sleep(.2)
                # Ask AI: a request streams, a change asks in the chat, Allow runs it, and nothing asks with full access.
                if not args.wine:
                    def assistant(action="", **value):
                        if action:
                            return ws.ask({"request": "StreamerzCoreAction", "domain": "ai_assistant", "action": action, "value": value, "id": "ai"})
                        return ws.ask({"request": "StreamerzCoreView", "domain": "ai_assistant", "id": "ai"})
                    def until(state):
                        deadline = time.monotonic() + 20
                        while (chat := assistant())["state"] != state:
                            if time.monotonic() >= deadline:
                                shot("ask-ai-failure")
                                raise RuntimeError(f"Ask AI never got to {state}: {chat}")
                            time.sleep(.05)
                        return chat
                    def commands():
                        return [c for c in ws.ask({"request": "GetCommands", "id": "commands"})["commands"] if c["name"].startswith("Pretend")]
                    assert assistant("set_enabled", enabled=True)["status"] == "ok"
                    load_page("Commands")
                    click("Ask AI", role="Button")
                    click(strings["ai.composer.placeholder"], role="TextInput")
                    hands("type", "--clearmodifiers", "make a command")
                    hands("key", "Return")
                    asked = [e for e in until("review")["timeline"] if e["kind"] == "confirmation"][-1]
                    time.sleep(.3)
                    shot("ask-ai-question")
                    assert assistant("allow", promptId=asked["promptId"])["status"] == "error", "a client must not answer for the streamer"
                    assert assistant("set_mode", mode="full")["status"] == "error", "a client must not give full access"
                    assert not commands(), "it ran before it was allowed"
                    click("Allow", role="Button")
                    chat = until("ready")
                    assert commands() and chat["activity"]["state"] in ("done", "idle"), chat
                    time.sleep(.3)
                    shot("ask-ai-answer")
                    # Full access, given in the window: it makes a command and deletes it, and nothing asks.
                    click(strings["ai.mode.ask"], role="Button")
                    click(strings["ai.mode.full"])
                    before, asked = len(commands()), len([e for e in chat["timeline"] if e["kind"] == "confirmation"])
                    click(strings["ai.composer.placeholder"], role="TextInput")
                    hands("type", "--clearmodifiers", "delete it")
                    hands("key", "Return")
                    deadline = time.monotonic() + 20
                    while not ((chat := assistant())["state"] == "ready" and [e for e in chat["timeline"] if e.get("name") == "delete"]):
                        assert time.monotonic() < deadline, f"full access never finished: {chat}"
                        time.sleep(.05)
                    assert chat["mode"] == "full" and chat["activity"]["state"] in ("done", "idle"), chat
                    assert len([e for e in chat["timeline"] if e["kind"] == "confirmation"]) == asked, "full access still asked"
                    assert len(commands()) == before, "the command it made wasn't deleted"
                    shot("ask-ai-full")
                    # What it built is on one card, opens on its page and is taken back in one press.
                    def tell(words):
                        click(strings["ai.composer.placeholder"], role="TextInput")
                        hands("type", "--clearmodifiers", words)
                        hands("key", "Return")
                    def built():
                        return [c for c in ws.ask({"request": "GetCommands", "id": "commands"})["commands"] if c["name"].startswith("Built")]
                    def when(true, what):
                        deadline = time.monotonic() + 20
                        while not true():
                            if time.monotonic() >= deadline:
                                shot("ask-ai-failure")
                                raise RuntimeError(f"Ask AI: {what}: {assistant()}")
                            time.sleep(.05)
                    tell("build it")
                    when(lambda: len(built()) == 6 and assistant()["state"] == "ready", "it never built")
                    time.sleep(.4)
                    shot("ask-ai-built")
                    click(strings["ai.end.undo_all"], role="Button")
                    when(lambda: not built(), "Undo all left something")
                    # A question of the agent is answered with buttons.
                    tell("ask me")
                    when(lambda: assistant()["state"] == "review", "it never asked")
                    time.sleep(.3)
                    shot("ask-ai-asks")
                    click("Teal")
                    click("Kick")
                    click(strings["ai.question.send"], role="Button")
                    when(lambda: assistant()["state"] == "ready", "the answer never arrived")
                    said = [e for e in assistant()["timeline"] if e["kind"] == "assistant"][-1]["markdown"]
                    assert "Teal" in said and "Kick" in said, said
                    # The models open above the message box, and picking one closes them.
                    click(strings["ai.ui.models"], role="Button")
                    time.sleep(.3)
                    shot("ask-ai-models")
                    box = {e["label"]: e for e in json.loads(ui("bounds "))}
                    large, message = box["Large"], box[strings["ai.composer.placeholder"]]
                    assert large["y"] + large["h"] <= message["y"], f"the models cover the message box: {large}, {message}"
                    click("Large")
                    deadline = time.monotonic() + 5
                    while assistant()["model"] != "large":
                        assert time.monotonic() < deadline, assistant()["model"]
                        time.sleep(.05)
                    assert assistant("set_enabled", enabled=False)["status"] == "ok"
                # Actions: the tree, the open action's editor, the pickers, the forms and the operations are the core's.
                def actions_page(action=""):
                    return ws.ask({"request": "StreamerzCoreView", "domain": "actions", "actionId": action, "id": "actions"})["actions"]
                assert actions_page()["editor"] is None
                added = ws.ask({"request": "StreamerzEditEntity", "kind": "act:action_add", "itemId": "", "changes": [{"field": 0, "value": "Smoke action"}], "id": "action-add"})
                assert added["status"] == "ok", added
                opened = added["saved"]
                trigger_form = ws.ask({"request": "StreamerzEntityForm", "kind": "act:trigger_add", "actionId": opened, "code": "101", "id": "trigger-form"})
                assert trigger_form["status"] == "ok", trigger_form
                trigger = ws.ask({"request": "StreamerzEditEntity", "kind": trigger_form["kind"], "itemId": "", "changes": [], "id": "trigger-add"})
                assert trigger["status"] == "ok", trigger
                sub_form = ws.ask({"request": "StreamerzEntityForm", "kind": "act:sub_add", "actionId": opened, "code": "99900", "anchor": "", "id": "sub-form"})
                assert sub_form["status"] == "ok", sub_form
                sub = ws.ask({"request": "StreamerzEditEntity", "kind": sub_form["kind"], "itemId": "", "changes": [], "id": "sub-add"})
                assert sub["status"] == "ok", sub
                editor = actions_page(opened)["editor"]
                assert [row["id"] for row in editor["triggers"]["nodes"]] == [trigger["saved"]], editor
                assert [row["id"] for row in editor["subs"]["nodes"]] == [sub["saved"]], editor
                for kind in ("trigger", "sub", "template"):
                    picker = ws.ask({"request": "StreamerzCoreView", "domain": "actions_picker", "kind": kind, "id": "picker"})
                    assert picker["status"] == "ok" and picker["nodes"], picker
                # The sidebar's fold button stays on top when a short window scrolls the page list.
                resize(1100, 320)
                load_page("Actions")
                hands("mousemove", "60", "150", "click", "--repeat", "12", "5")
                time.sleep(.3)
                fold = [e for e in json.loads(ui("bounds Show only the icons")) if e["label"] == "Show only the icons"]
                top = int(re.search(r" at (-?\d+)\.?\d*,(-?\d+)", ui("windows"))[2])
                assert fold and fold[0]["y"] - top < 40, f"the fold button scrolled away: {fold}, window top {top}"
                resize(1100, 800)
                # A notice that is only acknowledged has one button: Check now in a dev build says it doesn't update.
                load_page("Settings")
                type_value("Search settings", "history")
                assert any(e["label"] == "Keep chat history" for e in json.loads(ui("bounds Keep chat history")))
                type_value("Search settings", "")
                click("Check now")
                deadline = time.monotonic() + 10
                while not [e for e in json.loads(ui("bounds OK")) if e["label"] == "OK"] and time.monotonic() < deadline:
                    time.sleep(.05)
                every = json.loads(ui("bounds "))
                assert [e for e in every if "cancel-prompt" in e.get("path", "")], "no OK on the notice"
                assert not [e for e in every if "answer-prompt" in e.get("path", "")], "an empty second button on the notice"
                click("OK")
                # The trigger picker: the tree starts right under its search box (the box once took half the
                # dialog), and Cancel and OK sit in the dialog's footer, with no Close beside them.
                load_page("Actions")
                click("Smoke action")
                click("Triggers: Add")
                deadline = time.monotonic() + 10
                while not [e for e in json.loads(ui("bounds Core")) if e["label"] == "Core"] and time.monotonic() < deadline:
                    time.sleep(.05)
                # Measured once the dialog has finished opening: while it opens, its parts are still moving.
                gap, deadline = -1, time.monotonic() + 3
                while True:
                    search = [e for e in json.loads(ui("bounds Search triggers")) if e["label"] == "Search triggers"][0]
                    first = [e for e in json.loads(ui("bounds Core")) if e["label"] == "Core"][0]
                    gap = first["y"] - (search["y"] + search["h"])
                    if 0 <= gap < 48 or time.monotonic() > deadline:
                        break
                    time.sleep(.1)
                shot("trigger-picker")
                assert 0 <= gap < 48, f"the picker's tree is {gap}px under its search box"
                # The header's X is named Close too; a footer's Close button is wider.
                assert not [e for e in json.loads(ui("bounds Close")) if e["label"] == "Close" and e["w"] > 30], "a Close button under the picker's own"
                click("Cancel")
                # Help opens a parsed Markdown notice with structured metadata and zero horizontal overflow.
                assert ws.ask({"request": "StreamerzCoreAction", "domain": "actions", "action": "trigger_help", "itemId": trigger["saved"], "actionId": opened, "id": "trigger-help"})["status"] == "ok"
                deadline = time.monotonic() + 10
                while time.monotonic() < deadline:
                    if [e for e in json.loads(ui("bounds ")) if "prompt-markdown" in e.get("path", "")] and [e for e in json.loads(ui("bounds OK")) if "answer-prompt" in e.get("path", "")]:
                        break
                    time.sleep(.05)
                every = json.loads(ui("bounds "))
                assert any("prompt-meta" in e.get("path", "") for e in every), "missing help metadata header"
                assert any("prompt-markdown" in e.get("path", "") for e in every), "missing rendered markdown help body"
                assert json.loads(ui("overflow")) == [], f"help dialog overflowed: {ui('overflow')}"
                shot("trigger-help")
                click("OK")
                for operation, item in (("sub_toggle", sub["saved"]), ("trigger_toggle", trigger["saved"])):
                    done = ws.ask({"request": "StreamerzCoreAction", "domain": "actions", "action": operation, "itemId": item, "actionId": opened, "id": operation})
                    assert done["status"] == "ok", done
                assert ws.ask({"request": "StreamerzCoreAction", "domain": "actions", "action": "action_delete", "itemId": opened, "id": "action-delete"})["status"] == "ok"
                assert actions_page()["tree"]["nodes"] == []
                # Operations reach the core and the page follows: a new global shows up, then goes.
                load_page("Globals")
                saved = ws.ask({"request": "StreamerzEditEntity", "kind": "global", "itemId": "", "changes": [{"field": 0, "value": "smoke_global"}, {"field": 1, "value": "7"}], "id": "global-save"})
                assert saved["status"] == "ok", saved
                rows = ws.ask({"request": "StreamerzCoreView", "domain": "globals", "id": "globals"})["tables"][0]["rows"]
                assert any(row["id"] == "1|smoke_global" for row in rows), rows
                assert ws.ask({"request": "StreamerzDelete", "what": "global", "itemId": "1|smoke_global", "id": "global-delete"})["status"] == "ok"
                queues = ws.ask({"request": "StreamerzCoreAction", "domain": "queues", "action": "pause_all", "id": "pause"})
                assert queues["status"] == "ok", queues
                assert ws.ask({"request": "StreamerzCoreAction", "domain": "queues", "action": "resume_all", "id": "resume"})["status"] == "ok"
                assert ws.ask({"request": "StreamerzCoreSetting", "domain": "settings", "key": "instance_name", "value": name, "id": "name"})["status"] == "ok"
                assert ws.ask({"request": "StreamerzCoreStatus", "id": "status"})["status"] == "ok"
                # Chat: the page streams by cursor, sending needs text and a place to go, options read as sections.
                chat = ws.ask({"request": "StreamerzCoreView", "domain": "chat", "id": "chat"})
                assert chat["status"] == "ok" and len(chat["chat"]["platforms"]) == 4, chat
                assert ws.ask({"request": "StreamerzChat", "op": "send", "text": "  ", "id": "chat-empty"})["status"] == "error"
                assert ws.ask({"request": "StreamerzChat", "op": "show", "platform": "kick", "shown": False, "id": "chat-hide"})["status"] == "ok"
                assert ws.ask({"request": "StreamerzChat", "op": "show", "platform": "kick", "shown": True, "id": "chat-show"})["status"] == "ok"
                assert ws.ask({"request": "StreamerzChat", "op": "clear", "id": "chat-clear"})["status"] == "ok"
                options = ws.ask({"request": "StreamerzCoreView", "domain": "chat_options", "id": "chat-options"})
                keys = {row["key"] for section in options["sections"] for row in section["rows"]}
                assert len(options["sections"]) == 3 and {"chat_badge_limit", "keep_history", "chat_links"} <= keys, options
                assert ws.ask({"request": "StreamerzCoreSetting", "domain": "chat_options", "key": "chat_time", "value": True, "id": "chat-time"})["status"] == "ok"
                # Polls: with no account every button is off and says why; the form refuses an empty poll.
                polls = ws.ask({"request": "StreamerzCoreView", "domain": "polls", "id": "polls"})
                assert [table["kind"] for table in polls["tables"]] == ["poll", "prediction"], polls
                assert ws.ask({"request": "StreamerzCoreAction", "domain": "polls", "action": "lock", "id": "polls-lock"})["status"] == "error"
                refused = ws.ask({"request": "StreamerzEditEntity", "kind": "poll", "itemId": "", "changes": [], "id": "polls-empty"})
                assert refused["status"] == "error", refused
                created = ws.ask({"request": "StreamerzEditEntity", "kind": "user_group", "itemId": "", "changes": [{"field": 0, "value": "Smoke group"}], "id": "group-add"})
                assert created["status"] == "ok", created
                group = ws.ask({"request": "StreamerzCoreView", "domain": "groups", "id": "groups"})["tables"][0]["rows"][0]
                assert group["name"] == "Smoke group", group
                assert ws.ask({"request": "StreamerzCoreView", "domain": "group_members", "itemId": group["id"], "id": "members"})["tables"][0]["rows"] == []
                assert ws.ask({"request": "StreamerzCoreAction", "domain": "groups", "action": "delete", "itemId": group["id"], "id": "group-delete"})["status"] == "ok"
                quote = ws.ask({"request": "StreamerzEditEntity", "kind": "quote", "itemId": "", "changes": [{"field": 0, "value": "Smoke quote"}], "id": "quote-add"})
                assert quote["status"] == "ok", quote
                community = ws.ask({"request": "StreamerzCoreView", "domain": "community", "id": "community"})
                assert [tab["id"] for tab in community["tabs"]["options"]] == ["community_user", "quote", "credit"], community
                quotes = ws.ask({"request": "StreamerzCoreView", "domain": "community", "view": {"tab": "quote"}, "id": "community-quotes"})["tables"]
                assert [table["kind"] for table in quotes] == ["quote"], quotes
                assert quotes[0]["rows"][0]["cells"][1] == "Smoke quote", quotes[0]
                assert ws.ask({"request": "StreamerzCoreAction", "domain": "community", "action": "quote_delete", "itemId": quotes[0]["rows"][0]["id"], "id": "quote-delete"})["status"] == "ok"
                assert ws.ask({"request": "StreamerzCoreAction", "domain": "community", "action": "credits_test", "id": "credits-test"})["status"] == "ok"
                assert ws.ask({"request": "StreamerzCoreAction", "domain": "community", "action": "credits_reset", "id": "credits-reset"})["status"] == "ok"
                model = ws.ask({"request": "StreamerzCoreView", "domain": "commands", "id": "model"})
                assert model["tables"][0]["rows"][0]["cells"][4]["platforms"] == ["twitch", "youtube", "kick", "tiktok"], model
                load_page("Chat")
                click("Turn on chat history")
                assert ws.ask({"request":"StreamerzCoreView","domain":"chat","id":"history-enabled"})["chat"]["history"] is True
                load_page("Commands")
                for _ in range(2):
                    click("Add")
                    click("Cancel")
                click("Add")
                time.sleep(.25)
                shot("command-form-wide")
                type_value("Commands", "!smoke")
                type_value("Reply text", "Hello from smoke")
                click("More options")
                type_value("Name (optional)", "Smoke command")
                click("Add command")
                command_id = wait_saved("command", "Smoke command")["id"]
                shot("command-created")
                click("On/Off")
                reply = ws.ask({"request": "StreamerzGet", "what": "command", "itemId": command_id, "id": "read"})
                assert reply["item"]["enabled"] is False, reply
                click("Edit")
                type_value("Name (optional)", "Cancelled name")
                click("Cancel")
                reply = ws.ask({"request": "StreamerzGet", "what": "command", "itemId": command_id, "id": "read"})
                assert reply["item"]["name"] == "Smoke command", reply
                # Filtering and both row and empty-list menus use the same shared actions.
                type_value("Search", "Smoke command")
                click("Smoke command", role="Cell", button=3)
                shot("command-context-menu")
                click("Edit")
                type_value("Name (optional)", "Filtered command")
                click("Save")
                edited = wait_saved("command", "Filtered command")
                assert edited["id"] == command_id, edited
                type_value("Search", "no matching command")
                click("Nothing matches the search.", button=3)
                shot("empty-context-menu")
                click("Add")
                click("Cancel")
                type_value("Search", "")
                # Invalid numeric values stay in the dialog and leave the core unchanged.
                load_page("Timers")
                click("Add")
                type_value("Name", "Smoke timer")
                type_value("Interval", "invalid")
                click("Save draft")
                assert 'duration' in ui("tree").lower()
                shot("timer-validation")
                type_value("Interval", "45 s")
                click("Save draft")
                assert wait_saved("timer", "Smoke timer")["interval"] == 45
                click("Edit")
                type_value("Name", "Unsaved JSON timer")
                click("Edit JSON")
                shot("timer-json-draft")
                assert get("timer", "Smoke timer")["interval"] == 45
                click("Cancel")
                click("Edit")
                click("Edit JSON")
                hands("key", "Escape")
                deadline = time.monotonic() + 10
                while any("cancel-form" in entry.get("path", "") for entry in json.loads(ui("bounds "))):
                    if time.monotonic() >= deadline:
                        raise RuntimeError("Escape did not close the JSON editor")
                    time.sleep(.05)
                click("Edit")
                click("Edit JSON")
                type_value("Edit JSON", "broken")
                click("Save")
                assert "Not valid JSON" in ui("tree")
                item = get("timer", "Smoke timer")
                item["name"] = "JSON timer"
                type_value("Edit JSON", json.dumps(item))
                click("Save")
                assert wait_saved("timer", "JSON timer")["interval"] == 45
                # Two independently selected lists share the controller and forms.
                load_page("Files")
                click("Add")
                type_value("Name", "Smoke watcher")
                click("Enabled", role="CheckBox")
                click("OK")
                assert wait_saved("file_watcher", "Smoke watcher")["enabled"] is False
                shot("file-watcher-created")
                click("Add", occurrence=1)
                type_value("Name", "Smoke tail")
                click("Enabled", role="CheckBox")
                click("OK")
                assert wait_saved("file_tail", "Smoke tail")["enabled"] is False
                shot("file-tail-created")
                # Deleting a row has a cancellable in-window confirmation.
                click("Delete", occurrence=1)
                click("Cancel")
                assert get("file_tail", "Smoke tail")["name"] == "Smoke tail"
                # The click can land while the cancelled confirmation is still leaving: ask again if none opens.
                for attempt in range(3):
                    click("Delete", occurrence=1)
                    time.sleep(.5)
                    if any(entry["label"] == "Delete Smoke tail" for entry in json.loads(ui("bounds Delete Smoke tail"))):
                        break
                shot("delete-confirmation")
                click("Delete Smoke tail")
                time.sleep(.3)
                reply = ws.ask({"request":"StreamerzGet", "what":"file_tail", "name":"Smoke tail", "itemId":"", "id":"deleted"})
                assert reply["status"] == "error", reply
                load_page("Servers")
                for title, kind in (("WebSocket server","server_websocket"), ("HTTP server","server_http"), ("UDP server","server_udp"), ("Stream Deck server","server_stream_deck")):
                    click("Edit: " + title)
                    time.sleep(.3)
                    shot(kind + "-form")
                    type_value("Port", "0")
                    click("OK")
                    assert "1 to 65535" in ui("tree")
                    click("Cancel")
                click("HTTP server", role="Group", button=3)
                shot("server-settings-context-menu")
                click("Edit", role="MenuItem")
                time.sleep(.3)
                assert "HTTP server" in ui("tree")
                type_value("Port", "7488")
                click("OK")
                settings = ws.ask({"request":"StreamerzGet","what":"server_http","id":"http"})
                assert settings["item"]["port"] == 7488 and settings["item"]["autoStart"] is False, settings
                # Client changes keep disabled clients free of sockets and timers.
                click("Add")
                type_value("Name", "Smoke client")
                click("OK")
                assert wait_saved("websocket_client", "Smoke client")["autoConnect"] is False
                shot("websocket-client-created")
                controls = json.loads(ui("bounds Smoke client"))
                switches = [control for control in controls if "Switch" in control["role"]]
                assert switches and all(not control["enabled"] for control in switches), controls
                # Pending core input survives ending and recreating the renderer process.
                def ask_input():
                    client = smoke.Ws(expected_name=name)
                    try:
                        return client.ask({"request":"StreamerzRunSubaction", "item":{"type":1023,"title":"Smoke prompt","prompt":"Your name","outputVariable":"answer"}, "id":"prompt-run"})
                    finally:
                        client.s.close()
                with ThreadPoolExecutor(max_workers=1) as executor:
                    response = executor.submit(ask_input)
                    deadline = time.monotonic() + 10
                    while time.monotonic() < deadline:
                        prompts = ws.ask({"request":"StreamerzPrompts", "id":"pending"})["prompts"]
                        if prompts: break
                        time.sleep(.05)
                    assert prompts
                    prompt_id = prompts[0]["id"]
                    ui("toggle")
                    deadline = time.monotonic() + 10
                    while children() and time.monotonic() < deadline: time.sleep(.05)
                    assert not children()
                    assert ws.ask({"request":"StreamerzPrompts", "id":"pending"})["prompts"][0]["id"] == prompt_id
                    ui("toggle")
                    deadline = time.monotonic() + 10
                    while not children() and time.monotonic() < deadline: time.sleep(.05)
                    assert children(), "the renderer did not reopen"
                    ui("windows")
                    renderer = children()[0]
                    window = native_window(renderer)
                    time.sleep(.3)
                    type_value("Your name", "Streamer")
                    shot("core-input-restored")
                    click("OK")
                    assert response.result(timeout=10)["args"]["answer"] == "Streamer"
                # Malformed overlay options warn visibly while keeping valid high-range sliders working.
                for width, height in ((1100, 800), (540, 700)):
                    resize(width, height)
                    load_page("Overlays")
                    click("BrokenOverlay", role="Cell")
                    deadline = time.monotonic() + 10
                    while not any(e["label"] == strings["btn.settings"] and e.get("enabled", True) and e["h"] >= 26 for e in json.loads(ui("bounds " + strings["btn.settings"]))):
                        if time.monotonic() >= deadline:
                            raise RuntimeError("Overlays toolbar Settings button did not enable")
                        time.sleep(.05)
                    # The toolbar button is 28px high; the sidebar item with the same name is 24.
                    click(strings["btn.settings"], min_height=26)
                    deadline = time.monotonic() + 10
                    while not any("cancel-form" in e.get("path", "") for e in json.loads(ui("bounds "))):
                        if time.monotonic() >= deadline:
                            raise RuntimeError("BrokenOverlay settings form did not open")
                        time.sleep(.05)
                    tree_text = ui("tree")
                    assert "High slider" in tree_text, tree_text
                    assert "non_existent_widget" in tree_text, tree_text
                    bounds = json.loads(ui("bounds "))
                    assert any("Slider" in e["role"] for e in bounds), bounds
                    assert any("Alert" in e["role"] and "non_existent_widget" in e["label"] for e in bounds), bounds
                    no_overflow(f"broken-overlay-settings-{width}")
                    shot(f"broken-overlay-settings-{width}")
                    click(strings["dialogs.cancel"])
                # F2 renames the selected overlay directly with autofocus and Enter-to-save; Rename button works too.
                click("BrokenOverlay", role="Cell")
                hands("key", "F2")
                deadline = time.monotonic() + 10
                while not any("cancel-form" in e.get("path", "") for e in json.loads(ui("bounds "))):
                    if time.monotonic() >= deadline:
                        raise RuntimeError("F2 did not open the overlay rename dialog")
                    time.sleep(.05)
                hands("key", "ctrl+a", "BackSpace")
                hands("type", "--clearmodifiers", "RenamedOverlay")
                hands("key", "Return")
                deadline = time.monotonic() + 10
                while any("cancel-form" in e.get("path", "") for e in json.loads(ui("bounds "))) or not any(
                    r["cells"][1] == "RenamedOverlay"
                    for r in ws.ask({"request": "StreamerzCoreView", "domain": "overlays", "id": "overlays-renamed"})["tables"][0]["rows"]
                ):
                    if time.monotonic() >= deadline:
                        raise RuntimeError("F2 rename with Enter did not rename BrokenOverlay")
                    time.sleep(.05)
                click("RenamedOverlay", role="Cell")
                click(strings["btn.rename"], min_height=26)
                deadline = time.monotonic() + 10
                while not any("cancel-form" in e.get("path", "") for e in json.loads(ui("bounds "))):
                    if time.monotonic() >= deadline:
                        raise RuntimeError("Rename button did not open the overlay rename dialog")
                    time.sleep(.05)
                hands("key", "ctrl+a", "BackSpace")
                hands("type", "--clearmodifiers", "BrokenOverlay")
                hands("key", "Return")
                deadline = time.monotonic() + 10
                while any("cancel-form" in e.get("path", "") for e in json.loads(ui("bounds "))) or not any(
                    r["cells"][1] == "BrokenOverlay"
                    for r in ws.ask({"request": "StreamerzCoreView", "domain": "overlays", "id": "overlays-restored"})["tables"][0]["rows"]
                ):
                    if time.monotonic() >= deadline:
                        raise RuntimeError("Rename button did not rename RenamedOverlay back")
                    time.sleep(.05)
                warn_logs = ws.ask({"request": "GetLog", "lines": 100, "id": "warn-log"})["lines"]
                assert any("[WARN]" in line and "BrokenOverlay" in line and "non_existent_widget" in line for line in warn_logs), warn_logs
                # A real UI panic logs into the unified backend log, writes crash-ui-*.txt, keeps the backend alive,
                # auto-restores with a dismissible recovery banner, and pauses after repeated crashes.
                def wait_respawn(previous):
                    deadline = time.monotonic() + 20
                    while time.monotonic() < deadline:
                        current = children()
                        if len(current) == 1 and current[0] != previous:
                            return current[0]
                        time.sleep(.05)
                    raise RuntimeError(f"UI did not auto-restore after crash of pid {previous}; children={children()}")
                def trigger_panic(tag, msg):
                    reply = ws.ask({"request": "StreamerzUi", "id": tag, "do": "panic " + msg})
                    assert reply["status"] == "ok", reply
                resize(1100, 800)
                load_page("Commands")
                first_renderer = renderer
                trigger_panic("crash-1", "simulated smoke ui crash")
                assert app.poll() is None, "UI panic stopped the backend"
                assert ws.ask({"request": "GetInfo", "id": "alive-after-crash-1"})["status"] == "ok"
                renderer = wait_respawn(first_renderer)
                ui("windows")
                window = native_window(renderer)
                deadline = time.monotonic() + 10
                while "simulated smoke ui crash" not in ui("tree") and time.monotonic() < deadline:
                    time.sleep(.05)
                assert "simulated smoke ui crash" in ui("tree"), ui("tree")
                for width, height in ((540, 700), (1100, 800)):
                    resize(width, height)
                    no_overflow(f"ui-recovery-banner-{width}")
                    assert shot(f"ui-recovery-banner-{width}") == (width, height)
                click(strings["crash.ui_view_crashes"])
                deadline = time.monotonic() + 10
                while (ui("currentpage") != "Crashes" or ui("pageready") != "true") and time.monotonic() < deadline:
                    time.sleep(.05)
                assert ui("currentpage") == "Crashes"
                crashes_model = ws.ask({"request": "StreamerzCoreView", "domain": "crashes", "id": "crashes-after-panic"})
                assert crashes_model["status"] == "ok", crashes_model
                crash_rows = crashes_model["tables"][0]["rows"]
                assert any("simulated smoke ui crash" in row.get("detail", "") for row in crash_rows), crash_rows
                assert any("UI page:" in row.get("detail", "") for row in crash_rows), crash_rows
                ui_crash_rows = [row for row in crash_rows if "simulated smoke ui crash" in row.get("detail", "")]
                context_txt = here(ui_crash_rows[0]["id"]).with_name("context.txt").read_text()
                assert "[UI] navigated to Commands" in context_txt, context_txt
                shot("ui-crash-crashes-page")
                click(strings["crash.ui_view_log"])
                deadline = time.monotonic() + 10
                while (ui("currentpage") != "Log" or ui("pageready") != "true") and time.monotonic() < deadline:
                    time.sleep(.05)
                assert ui("currentpage") == "Log"
                unified_logs = ws.ask({"request": "GetLog", "lines": 200, "id": "unified-ui-log"})["lines"]
                assert any("[FATAL] [UI]" in line and "simulated smoke ui crash" in line for line in unified_logs), unified_logs
                close_matches = [e for e in json.loads(ui("bounds " + strings["dialogs.close"])) if e["label"] == strings["dialogs.close"] and "dismiss-crash-banner" in e.get("path", "")]
                assert len(close_matches) == 1, close_matches
                click(strings["dialogs.close"], role="Button")
                assert not any("ui-recovery-banner" in e.get("path", "") for e in json.loads(ui("bounds "))), "recovery banner stayed open"
                # Crash 2 still restores; Crash 3 stops auto-restore within the 60s window while keeping the backend alive.
                second_renderer = renderer
                trigger_panic("crash-2", "simulated smoke ui crash 2")
                renderer = wait_respawn(second_renderer)
                ui("windows")
                window = native_window(renderer)
                deadline = time.monotonic() + 10
                while "simulated smoke ui crash 2" not in ui("tree") and time.monotonic() < deadline:
                    time.sleep(.05)
                assert "simulated smoke ui crash 2" in ui("tree"), ui("tree")
                trigger_panic("crash-3", "simulated smoke ui crash 3")
                deadline = time.monotonic() + 15
                while children() and time.monotonic() < deadline:
                    time.sleep(.05)
                assert not children(), "3rd crash should not leave renderer running"
                time.sleep(2)
                assert not children(), f"crash loop did not pause auto-restore: {children()}"
                assert app.poll() is None, "crash loop stopped the backend"
                assert ws.ask({"request": "GetInfo", "id": "alive-after-crash-loop"})["status"] == "ok"
                loop_logs = ws.ask({"request": "GetLog", "lines": 100, "id": "loop-log"})["lines"]
                assert any("[ERROR]" in line and "auto-restore paused" in line for line in loop_logs), loop_logs
                # Manual reopen still works and resets the recovery budget.
                ui("toggle")
                deadline = time.monotonic() + 15
                while not children() and time.monotonic() < deadline:
                    time.sleep(.05)
                assert children(), "manual toggle did not reopen after crash loop"
                ui("windows")
                renderer = children()[0]
                window = native_window(renderer)
                load_page("Commands")
                click("Hide")
                deadline = time.monotonic() + 15
                while (bool(children()) if windows_build else Path(f"/proc/{renderer}").exists()) and time.monotonic() < deadline:
                    time.sleep(.05)
                assert not (bool(children()) if windows_build else Path(f"/proc/{renderer}").exists()), "hiding left the renderer alive"
                assert app.poll() is None, "hiding stopped the backend"
                reply = ws.ask({"request": "GetInfo", "id": "hidden"})
                assert reply.get("status") == "ok", reply
                time.sleep(3)
                def ticks():
                    if on_windows:
                        return smoke.windows_use(app.pid)[0]
                    fields = Path(f"/proc/{app.pid}/stat").read_text().rsplit(")", 1)[1].split()
                    return (int(fields[11]) + int(fields[12])) / os.sysconf("SC_CLK_TCK")
                started, began = ticks(), time.monotonic()
                time.sleep(5)
                elapsed = time.monotonic() - began
                cpu = 100 * (ticks() - started) / elapsed
                if on_windows:
                    rss = smoke.windows_use(app.pid)[1]
                else:
                    status = Path(f"/proc/{app.pid}/status").read_text().splitlines()
                    rss = int(next(line.split()[1] for line in status if line.startswith("VmRSS:")))
                    (out / "smaps-rollup.txt").write_text(Path(f"/proc/{app.pid}/smaps_rollup").read_text())
                    # Where the memory is, by what is mapped (the program, each library, the heap), largest first.
                    # The program's own pages are dropped when hidden only if no other running copy of the same
                    # file shares them (an MCP server started from this build does): measure with none running.
                    by_file, name = {}, ""
                    for line in Path(f"/proc/{app.pid}/smaps").read_text().splitlines():
                        head = line.split()
                        if head and "-" in head[0] and not head[0].endswith(":"):
                            name = head[5] if len(head) > 5 else "(anonymous)"
                        elif line.startswith("Rss:"):
                            by_file[name] = by_file.get(name, 0) + int(head[1])
                    (out / "smaps-by-file.txt").write_text("".join(f"{kib:8} KiB  {name}\n" for name, kib in sorted(by_file.items(), key=lambda item: -item[1]) if kib))
                (out / "measurements.json").write_text(json.dumps({"theme":args.theme, "hidden_rss_kib": rss, "idle_cpu_percent_one_core":cpu, "sample_seconds":elapsed, "setup": "isolated development backend after renderer exit, no live connections", "wine":args.wine}, indent=2) + "\n")
                print(f"ok: shared forms, cancellation, toggle, native window captures, renderer exit, live backend; RSS {rss} KiB, idle CPU {cpu:.2f}%", flush=True)
            finally:
                if ws is not None:
                    ws.s.close()
                if app.poll() is None:
                    app.terminate()
                    app.wait(timeout=15)
                if args.wine:
                    subprocess.run([os.environ.get("WINESERVER", "wineserver"), "-k"], env=env, check=False)


if __name__ == "__main__":
    main()

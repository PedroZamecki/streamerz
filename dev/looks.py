#!/usr/bin/env python3
"""Pictures of the full-canvas looks as this computer's own browser draws them, on Linux or Windows. Under a minute.

    python3 -P dev/looks.py [target/fast/Streamerz] [--out FOLDER] [--looks curtain-call,departures]

It adds the looks to a Streamerz of its own, asks it for pictures (`overlay_shot`: a browser with no window) and fails on
a page that is empty or complains. A page that OBS puts over the look's background is drawn over it here too. Look at the
pictures: only a person can say that they are right.
"""
import sys
sys.path.append(sys.path.pop(0))  # dev/locale.py would hide the standard module
import argparse
import json
import os
import shutil
import subprocess
import tempfile
import time
import uuid
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

WINDOWS = os.name == "nt"
ROOT = Path(__file__).resolve().parents[1]
sys.path.append(str(ROOT / "dev"))
import harness  # noqa: E402

# Written into the test's own copy: the two layers as they stand in the look's scene.
SCENE = '<style>body{{margin:0}}iframe{{position:fixed;border:0;width:100%;height:100%}}</style>' \
        '<iframe src="{background}"></iframe><iframe src="{page}"></iframe>'
OVER = ["starting", "frame", "ending-vertical"]
PAGES = ["starting", "alerts", "chat", "frame", "labels", "ending-vertical", "alerts-vertical"]


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("binary", nargs="?", type=Path, default=ROOT / "target/fast/Streamerz")
    parser.add_argument("--out", type=Path, default=ROOT / "target/looks")
    parser.add_argument("--looks", default="curtain-call,night-market,mission-control,liner-notes,front-page,porthole,departures")
    args = parser.parse_args()
    out = args.out.resolve()
    out.mkdir(parents=True, exist_ok=True)
    harness.PORT, http = harness.free_port(), harness.free_port()
    name, failed = "Streamerz looks test " + uuid.uuid4().hex, []
    with tempfile.TemporaryDirectory(prefix="streamerz-looks-", ignore_cleanup_errors=WINDOWS) as folder:
        fixture = Path(folder) / "fixture.json"
        fixture.write_text(json.dumps({"setup_completed": True, "start_hidden": True, "updates": "ignore", "instance_name": name,
                                       "websockets": {"port": harness.PORT}}))
        binary = Path(shutil.copy2(args.binary, Path(folder) / ("Streamerz.exe" if WINDOWS else "Streamerz")))
        env = dict(harness.env, HOME=folder, XDG_CONFIG_HOME=folder, XDG_CACHE_HOME=f"{folder}/cache", XDG_DATA_HOME=f"{folder}/data",
                   STREAMERZ_DEV_PORT=str(harness.PORT))
        if WINDOWS:
            env.update(APPDATA=folder, LOCALAPPDATA=folder, TEMP=folder, TMP=folder)
        with (out / "runtime.log").open("w") as log:
            app = subprocess.Popen([str(binary), "--config", str(fixture)], env=env, stdout=log, stderr=log)

        def ask(**request):
            deadline = time.monotonic() + 30
            while True:
                try:
                    ws = harness.Ws(expected_name=name)
                    break
                except OSError:
                    if time.monotonic() > deadline or app.poll() is not None:
                        raise
                    time.sleep(.1)
            ws.s.settimeout(60)
            try:
                return ws.ask({"id": "looks", **request})
            finally:
                ws.s.close()

        try:
            ask(request="StreamerzSave", what="server_http", item={"autoStart": True, "address": "127.0.0.1", "port": http})
            overlays = {}
            for slug in args.looks.split(","):
                said = ask(request="StreamerzOverlay", op="add_example", slug="theme-" + slug)
                assert said["status"] == "ok", said
                overlays[slug] = slug.replace("-", " ").title()
                said = ask(request="StreamerzOverlay", op="save", overlay=overlays[slug], files={
                    f"scene-{page}.html": SCENE.format(page=page + ".html", background="background-vertical.html" if page.endswith("-vertical")
                                                       else "background.html") for page in OVER})
                assert said["status"] == "ok", said

            def shot(job):
                slug, page = job
                tall = page.endswith("-vertical")
                file = f"scene-{page}.html" if page in OVER else page + ".html"
                said = ask(request="StreamerzOverlay", op="shot", overlay=overlays[slug], file=file, width=1080 if tall else 1920,
                           height=1920 if tall else 1080, waitMs=3500, test=1, path=str(out / f"{slug}-{page}.png"))
                errors = said.get("errors") or []
                ok = said["status"] == "ok" and not errors and (out / f"{slug}-{page}.png").stat().st_size > 10_000
                print("ok  " if ok else "FAIL", slug, page, "" if ok else json.dumps(said)[:600], flush=True)
                if not ok:
                    failed.append(job)

            with ThreadPoolExecutor(3) as pool:
                list(pool.map(shot, [(slug, page) for slug in overlays for page in PAGES]))
        finally:
            app.terminate()
            try:
                app.wait(10)
            except subprocess.TimeoutExpired:
                app.kill()
    print(f"{len(failed)} failed" if failed else f"ok: pictures in {out}")
    raise SystemExit(bool(failed))


if __name__ == "__main__":
    main()

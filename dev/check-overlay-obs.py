#!/usr/bin/env python3
"""Verify a local pilot overlay in an isolated OBS Browser Source on DISPLAY=:99."""
import base64
import importlib.util
import io
import os
from pathlib import Path
import socket
import subprocess
import sys
import tempfile
import time
from urllib.parse import urlsplit

from PIL import Image


def load(name, filename):
    spec = importlib.util.spec_from_file_location(name, Path(__file__).with_name(filename))
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def check(address):
    url = urlsplit(address)
    if url.scheme != "http" or url.hostname != "127.0.0.1":
        raise ValueError("The OBS probe accepts only a local Streamerz overlay URL")
    fixtures = load("obs_fixtures", "test-obs-outputs.py")
    harness = load("obs_cloud_socket", "harness.py")
    with tempfile.TemporaryDirectory(prefix="streamerz-pack-obs-") as scratch:
        folder = Path(scratch)
        with socket.socket() as listener:
            listener.bind(("127.0.0.1", 0))
            harness.PORT = listener.getsockname()[1]
        fixtures.settings(folder, "stock", harness.PORT)
        (folder / "obs-studio/plugins").unlink()
        env = dict(os.environ, DISPLAY=":99", QT_QPA_PLATFORM="xcb", XDG_CONFIG_HOME=scratch)
        for key in ("WAYLAND_DISPLAY", "OBS_PLUGINS_PATH", "OBS_PLUGINS_DATA_PATH"):
            env.pop(key, None)
        with (folder / "obs.log").open("w") as log:
            obs = subprocess.Popen(
                ["obs", "--multi", "--only-bundled-plugins", "--disable-missing-files-check",
                 "--disable-gpu", "--password-store=basic", "--no-first-run"],
                env=env, stdout=log, stderr=log,
            )
            try:
                deadline = time.monotonic() + 30
                while time.monotonic() < deadline and obs.poll() is None:
                    try:
                        ws = harness.Ws()
                        break
                    except OSError:
                        time.sleep(0.1)
                else:
                    raise RuntimeError("The isolated OBS WebSocket did not start")
                try:
                    ws.ask({"op": 1, "d": {"rpcVersion": 1, "eventSubscriptions": 0}})

                    def request(kind, data):
                        # OBS answers 207 until its scenes have loaded after the WebSocket starts.
                        ready = time.monotonic() + 30
                        while True:
                            response = ws.ask({"op": 6, "d": {
                                "requestId": "cloud-overlay", "requestType": kind, "requestData": data,
                            }})["d"]
                            if response["requestStatus"].get("code") != 207 or time.monotonic() > ready:
                                break
                            time.sleep(0.25)
                        if not response["requestStatus"]["result"]:
                            raise RuntimeError(f"OBS {kind}: {response['requestStatus']}")
                        return response.get("responseData", {})

                    request("CreateInput", {
                        "sceneName": "Scene", "inputName": "Streamerz Cloud Pilot", "inputKind": "browser_source",
                        "inputSettings": {"url": address, "width": 540, "height": 180}, "sceneItemEnabled": True,
                    })
                    deadline = time.monotonic() + 30
                    while time.monotonic() < deadline:
                        result = request("GetSourceScreenshot", {
                            "sourceName": "Streamerz Cloud Pilot", "imageFormat": "png",
                            "imageWidth": 54, "imageHeight": 18,
                        })
                        pixels = base64.b64decode(result["imageData"].split(",", 1)[1])
                        with Image.open(io.BytesIO(pixels)) as preview:
                            corner = preview.convert("RGB").getpixel((2, 2))
                        if all(abs(actual - wanted) < 4 for actual, wanted in zip(corner, (20, 190, 70))):
                            print("PASS protected Streamerz pack pixels in OBS Browser Source")
                            return
                        time.sleep(0.25)
                    raise RuntimeError(f"The protected overlay did not render in OBS: {corner}")
                finally:
                    ws.s.close()
            except Exception:
                print((folder / "obs.log").read_text()[-8000:], file=sys.stderr)
                raise
            finally:
                if obs.poll() is None:
                    obs.kill()
                obs.wait(timeout=10)


if __name__ == "__main__":
    check(sys.argv[1])

"""The only OBS is dev/fake_obs.py, with its own settings and a private port."""
import asyncio
import json
from pathlib import Path
import subprocess as sp
import sys

from fake_obs import ObsWsClient
from floating import stop


def install_obs(w):
    root = w.home / "obs-studio"
    (root / "basic").mkdir(parents=True)
    (root / "global.ini").write_text(f"[General]\nLastVersion={32 << 24}\n")
    config = root / "plugin_config/obs-websocket/config.json"
    config.parent.mkdir(parents=True)
    config.write_text(json.dumps(dict(server_enabled=True, server_port=w.obs_port, auth_required=False)))


def open_obs(w):
    w.fake = sp.Popen([sys.executable, "-P", Path(__file__).resolve().parents[1] / "fake_obs.py",
                       "--port", str(w.obs_port)], env=w.env, stdout=sp.DEVNULL)
    w.stack.callback(stop, w.fake)


def connect(w):
    w.observe("Start Streamerz for the first time", "Guided setup offers a choice of services and an OBS step.", "Skip setup")
    w.click("Review", "OBS is found locally. Connect OBS is available.", "Connect OBS",
            action="Review step 3, Connect OBS Studio", index=1)
    w.click("Connect OBS", "OBS Studio says Connected and the footer shows one connection.",
            lambda: not w.has("Connect OBS") and "connected and identified" in w.log.read_text())


def first(w):
    install_obs(w)
    open_obs(w)
    w.start(setup=True)
    connect(w)


async def source(port):
    async with ObsWsClient("127.0.0.1", port) as obs:
        return await obs.request("GetSceneItemList", {"sceneName": "Live"})


def overlay(w):
    first(w)
    w.click("Overlays", "The empty page offers ready-made examples.", "Examples")
    w.click("Examples", "Clock is selected with a description and an Add to OBS button.", "Clock")
    if not w.has("Add to OBS"):
        raise RuntimeError("Clock has no Add to OBS button")
    w.click("Add to OBS", "A confirmation names the Live scene and the local server.", "Cancel")
    w.click("Add to OBS", "The example is added and OBS receives the Clock browser source.",
            lambda: not w.has("Cancel"), role="Button")
    w.click("Close", "Clock appears in the list and the overlay server is on.", "Clock", index=-1)
    if not any("clock" in item["sourceName"].lower() for item in asyncio.run(source(w.obs_port))["responseData"]["sceneItems"]):
        w.fail("No Clock source in Live")

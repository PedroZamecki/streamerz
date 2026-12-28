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


def open_obs(w, *more):
    w.fake = sp.Popen([sys.executable, "-P", Path(__file__).resolve().parents[1] / "fake_obs.py",
                       "--port", str(w.obs_port), *more], env=w.env, stdout=sp.DEVNULL)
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


async def go_live(port):
    """As someone would in OBS: the main stream, a horizontal and a vertical extra one."""
    async with ObsWsClient("127.0.0.1", port) as obs:
        await obs.request("StartStream")
        for name in ("Kick", "TikTok"):
            await obs.request("CallVendorRequest", dict(vendorName="aitum-multistream", requestType="start_output",
                                                        requestData=dict(name=name)))


def outputs(w, locale="en_US", width=None):
    words = json.loads((Path(__file__).resolve().parents[2] / f"assets/locales/{locale}.json").read_text())
    open_obs(w, "--plugins", "aitum-multistream,aitum-vertical", "--stuck", "TikTok")
    w.start(locale=locale, obs=dict(connections=[dict(id="main", name="OBS", host="127.0.0.1", port=w.obs_port,
                                                      autoConnect=True, reconnect=True)]))
    w.words = words
    # The stand-in OBS knows less than the page asks, and a private desktop shows no notices.
    w.expected += [r"\[ERROR\] OBS Get\w+: Your request type `\w+` is not valid\.", r"\[WARN\] Toast \(Streamerz: .*"]
    end, start = words["studio.end_all"], words["studio.go_all"]
    w.ask("StreamerzConnection", kind="obs_connection", itemId="main", action="connect")
    if w.ui("page Stream") != "ok":
        raise RuntimeError("No Stream page")
    w.observe("Open the Stream page", "OBS is connected and nothing is live.", start)
    w.begin("Start three outputs in OBS itself", "Within a second the page offers to end them.")
    asyncio.run(go_live(w.obs_port))
    w.check(end, 1.5)
    w.click(end, "The review names the main stream, Kick and TikTok, all of them to be stopped.", words["studio.confirm_end"])
    if width:
        window = w.desk.run("xdotool", "search", "--onlyvisible", "--name", "^Streamerz").splitlines()[-1].decode()
        w.desk.run("xdotool", "windowsize", window, str(width), "700")
        w.observe("Make the window narrow", "The review still shows whole lines and both buttons.", words["studio.confirm_end"])
    w.click(words["studio.confirm_end"], "The main stream and Kick stopped. TikTok says OBS did not confirm that it stopped.",
            lambda: w.has(words["studio.retry_failed"]), seconds=16)
    w.click(words["studio.retry_failed"], "TikTok stopped too, and nothing says Live.",
            lambda: not w.has(words["studio.retry_failed"]), seconds=16)
    w.click(words["dialogs.close"], "The review closes and the scenes are back.",
            lambda: not w.has(words["dialogs.close"]))


def outputs_pt(w):
    """The longest words, in a narrow window."""
    outputs(w, "pt_BR", 640)

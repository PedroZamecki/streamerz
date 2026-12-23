#!/usr/bin/env python3
"""Makes an overlay page a film in a real OBS and puts it back (Linux).

    python3 -P dev/test-lighter.py BINARY [--module streamerz-obs.so] [--group FOLDER --pages sky.html,frame.html] [--pictures FOLDER]

BINARY needs the development tools (`cargo build --profile fast --features dev-ui`). OBS and Streamerz are
private ones, as in dev/stream-cost.py: nothing of the streamer's is read or changed. It says what OBS cost
before and after. Needs sway, wtype, obs and a Chromium browser.
"""
import argparse
import importlib.util
import json
from pathlib import Path
import sys
import tempfile
import time

ROOT = Path(__file__).resolve().parent.parent
spec = importlib.util.spec_from_file_location("cost", ROOT / "dev/stream-cost.py")
cost = importlib.util.module_from_spec(spec)
spec.loader.exec_module(cost)

# One that moves by itself, one that shows what is behind it too, one that never moves, one that waits for chat.
PAGES = {
    "sky.html": "<!doctype html>" + cost.PAGE.split(">", 1)[1].replace("transparent", "#123").replace("t/1100", "t/1800") % 90,
    "ring.html": "<!doctype html><style>i{position:absolute;inset:20%;border:9px solid #f0a;border-radius:50%;"
                 "animation:a 6s linear infinite}@keyframes a{50%{transform:scale(.6)}}</style><i></i>",
    "frame.html": "<!doctype html><style>body{margin:0;height:100vh;box-sizing:border-box;border:20px solid #0af}</style><h1>Hi</h1>",
    "chat.html": "<!doctype html><ul></ul><script>streamerz.chat(l => document.querySelector('ul').append(l.text))</script>",
}


def check(ok, what, *more):
    print("PASS" if ok else "FAIL", what, *([] if ok else more), flush=True)
    check.failed += not ok


check.failed = 0


def state(obs):
    """What every scene shows, for comparing before and after."""
    out = {}
    for canvas in obs.ask("GetCanvasList")["canvases"]:
        where = {"canvasUuid": canvas["canvasUuid"]}
        for scene in obs.ask("GetSceneList", **where)["scenes"]:
            items = obs.ask("GetSceneItemList", sceneName=scene["sceneName"], **where)["sceneItems"]
            out[scene["sceneName"]] = [
                (i["sourceName"], i["inputKind"], i["sceneItemEnabled"], i["sceneItemLocked"], i["sceneItemBlendMode"],
                 {k: v for k, v in i["sceneItemTransform"].items()}) for i in items]
    return out


def works(obs, seconds=4):
    ids = cost.tree(obs.process.pid)
    before, start = [cost.used(p) for p in ids], time.monotonic()
    time.sleep(seconds)
    took, after = time.monotonic() - start, [cost.used(p) for p in ids]
    return [sum(max(0, a[n] - b[n]) for a, b in zip(after, before)) / took * 100 for n in (0, 1)]


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("binary", type=Path)
    parser.add_argument("--module", type=Path)
    parser.add_argument("--group", type=Path)
    parser.add_argument("--pages")
    parser.add_argument("--pictures", type=Path)
    options = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="lighter-", dir=ROOT / "target") as name:
        folder = Path(name)
        group = options.group
        if not group:
            group = folder / "overlay"
            group.mkdir()
            for page, html in PAGES.items():
                (group / page).write_text(html)
        pages = options.pages.split(",") if options.pages else list(PAGES)
        http = cost.free_port()
        desktop = cost.Desktop(folder)
        obs = app = None
        try:
            obs = cost.Obs(folder, desktop, options.module, f"http://127.0.0.1:{http}/overlays/Cost", pages)
            app = cost.App(folder, desktop, options.binary, obs.port, http, group)
            app.ws.s.settimeout(280)
            app.open("Accounts")
            app.connect(http)
            for item in obs.ask("GetInputList")["inputs"]:
                if item["inputKind"] == "browser_source":
                    obs.ask("PressInputPropertiesButton", inputName=item["inputName"], propertyName="refreshnocache")
            first = f"{Path(pages[0]).stem} Overlay scene"
            item = obs.ask("GetSceneItemId", sceneName="Overlay scene", sourceName=first)["sceneItemId"]
            where = {"sceneName": "Overlay scene", "sceneItemId": item}
            obs.ask("SetSceneItemTransform", sceneItemTransform={"positionX": 40, "scaleX": 0.9, "scaleY": 0.9}, **where)
            obs.ask("SetSceneItemLocked", sceneItemLocked=True, **where)
            time.sleep(3)

            def do(op, **value):
                start = time.monotonic()
                answer = app.ask(request="StreamerzCoreAction", domain="stream", action=f"lighter.{op}", itemId="",
                                 value=value, **{"from": "mcp"})
                print(f"     {op}: {time.monotonic() - start:.1f} s", flush=True)
                return answer.get("result") or answer

            before, costs = state(obs), works(obs)
            if options.pictures:
                desktop.picture(options.pictures / "lighter-before.png")
            found = do("check")
            kinds = {row["name"]: row["kind"] for row in found["rows"]}
            for row in found["rows"]:
                print("    ", row["name"], "|", row["text"], "|", "ticked" if row["ticked"] else "")
            for row in found["stay"]:
                print("    ", row["name"], "|", row["why"])
            check(found["state"] == "ready" and not found["failed"], "every source is looked at", found)
            if not options.group:
                check(kinds.get(first) == "film" and kinds.get("frame Overlay scene") == "picture", "a film and a picture", kinds)
                stay = {row["name"].split(" ")[0] for row in found["stay"]}
                check(stay == ({"chat"} if options.module else {"chat", "ring"}), "a page that follows the chat stays", found["stay"])
            check(state(obs) == before, "looking changes nothing")
            made = do("apply", ids=[row["id"] for row in found["rows"]])
            check(not made["failed"] and len(made["made"]) == len(kinds), "all are made", made["failed"])
            check(all(m["seam"] is None or m["seam"] < 2 for m in made["made"]), "no seam shows", made["made"])
            now = state(obs)
            shown = lambda scenes: {scene: [(i[0], i[5]["positionX"], i[5]["scaleX"], i[3]) for i in items if i[2]]
                                    for scene, items in scenes.items()}
            check(shown(now) == shown(before), "the same names in the same places", shown(now), shown(before))
            quiet = [obs.ask("GetSourcePrivateSettings", sourceName=i["inputName"])["sourceSettings"].get("mixer_hidden")
                     for i in obs.ask("GetInputList")["inputs"] if i["inputKind"] == "ffmpeg_source"]
            check(all(quiet), "films without a sound have no row in the mixer", quiet)
            time.sleep(3)
            media = [i for i in obs.ask("GetInputList")["inputs"] if i["inputKind"] == "ffmpeg_source"]
            playing = [obs.ask("GetMediaInputStatus", inputName=i["inputName"])["mediaState"] for i in media]
            check(all(p == "OBS_MEDIA_STATE_PLAYING" for p in playing), "the films play", playing)
            after = works(obs)
            print(f"     OBS: CPU {costs[0]:.0f}% to {after[0]:.0f}%, graphics {costs[1]:.0f}% to {after[1]:.0f}%")
            if options.pictures:
                desktop.picture(options.pictures / "lighter-after.png")
            if not options.group:
                page = do("list")
                check(not any(m["changed"] for m in page["made"]), "none is of an older look")
                # A development build works on a copy of its settings.
                log = (folder / "app.log").read_text()
                home = Path(log.split("config: ", 1)[1].splitlines()[0]).parent
                (home / "groups" / cost.STORE / "sky.html").write_text(PAGES["sky.html"].replace("#123", "#321"))
                time.sleep(6)
                page = do("list")
                old = [m["id"] for m in page["made"] if m["changed"]]
                check(old, "a changed page is noticed", page["made"])
                again = do("again", ids=old[:1])
                check(not again["failed"], "its film is made again", again["failed"])
            back = do("undo", ids=[m["id"] for m in made["made"]])
            check(not back["failed"] and not back["made"], "all are put back", back["failed"], back["made"])
            check(state(obs) == before, "OBS is as it was", state(obs), before)
        except BaseException:
            for log in ("obs.log", "app.log"):
                if (folder / log).exists():
                    print(log, (folder / log).read_text(errors="replace")[-1500:], file=sys.stderr)
            raise
        finally:
            for part in (app, obs, desktop):
                if part:
                    part.stop()
    print("failed:", check.failed)
    sys.exit(bool(check.failed))


if __name__ == "__main__":
    main()

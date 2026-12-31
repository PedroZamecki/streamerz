#!/usr/bin/env python3
"""Fill the Chat page with injected messages and save screenshots (DISPLAY=:99).

Usage: dev/ui-chat.py [--bin target/fast/Streamerz] [--out target/ui-shots] [--size 1100x800] [--theme dark]
Writes chat-SIZE.png (lines), chat-card-SIZE.png (a user card) and chat-options-SIZE.png (the options dialog).
"""
import argparse
import json
import os
import subprocess
import sys
import tempfile
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import harness as smoke  # noqa: E402

MESSAGES = [
    ("twitch", "ana_dev", "moderator", "Hello everyone, welcome to the stream Kappa"),
    ("kick", "bruno", "viewer", "this is a much longer message that has to wrap over more than one line of the chat list so the row grows and we can check how the layout copes with it"),
    ("youtube", "Carla", "subscriber", "oi gente, tudo bem? \U0001F600"),
    ("tiktok", "dani", "viewer", "first time here!"),
    ("twitch", "edu", "vip", "@ana_dev can you check the settings page?"),
    ("twitch", "fabi", "broadcaster", "!commands"),
    ("kick", "umana", "broadcaster", "@bruno welcome to my channel"),
    ("kick", "pedro", "moderator", "keep it civil please"),
    ("kick", "vera", "vip", "good game"),
    ("kick", "sol", "subscriber", "sub here"),
    ("youtube", "Dono", "broadcaster", "owner talking"),
    ("youtube", "Mod", "moderator", "mod talking"),
    ("youtube", "Mem", "subscriber", "member talking"),
    ("tiktok", "host", "broadcaster", "host talking"),
    ("tiktok", "mod", "moderator", "mod talking"),
]
# Messages from other channels of a shared chat: their picture, with the platform's logo on it.
SHARED = {"sourceBroadcasterId": "12826", "sourceBroadcasterUsername": "twitch", "sourceBroadcasterDisplayName": "Twitch"}
UNKNOWN = {"sourceBroadcasterId": "0", "sourceBroadcasterUsername": "", "sourceBroadcasterDisplayName": "nobody_here"}


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--bin", type=Path, default=Path("target/fast/Streamerz"))
    parser.add_argument("--out", type=Path, default=Path("target/ui-shots"))
    parser.add_argument("--size", default="1100x800")
    parser.add_argument("--theme", default="dark")
    parser.add_argument("--view", default="", help="the Show choice: side, or a platform id (default: all together)")
    parser.add_argument("--down", default="", help="a platform whose chat is disconnected after its lines came")
    parser.add_argument("--fade", type=int, default=0, help="the fade in of new lines, in ms")
    parser.add_argument("--type", default="", help="text typed into the first send box once the lines are in")
    parser.add_argument("--pick", default="", help="after --type: an emote searched for in the list and picked")
    parser.add_argument("--picker", action="store_true",
                        help="open the emote list: shots of its first tab and of the 7TV tab")
    parser.add_argument("--lines", type=int, default=0, help="extra lines to inject, to test scrolling")
    args = parser.parse_args()
    args.out.mkdir(parents=True, exist_ok=True)
    width, height = (int(part) for part in args.size.split("x"))
    with tempfile.TemporaryDirectory() as folder:
        config = {"start_hidden": False, "locale": "en_US", "theme": args.theme, "desktop_colors": False, "updates": "ignore",
                  "instance_name": "ui-shot", "websockets": {"port": smoke.PORT},
                  "window": {"chat": {"saveHistory": True, "fadeIn": args.fade}, "chat_view": args.view,
                             # Sent before: emoji, and WIDE, which is only seen in chat (not offered).
                             "emoteUse": [{"platform": "twitch", "name": name, "url": url, "count": count}
                                          for name, url, count in (
                                              ("\U0001F602", "https://cdn.jsdelivr.net/gh/jdecked/twemoji@17.0.3/assets/72x72/1f602.png", 9),
                                              ("WIDE", "https://emotes.test/WIDE.png", 8),
                                              ("\U0001F44D", "https://cdn.jsdelivr.net/gh/jdecked/twemoji@17.0.3/assets/72x72/1f44d.png", 5))]},
                  # A fake Twitch account, so the send box is on (dev mode keeps what it sends).
                  "twitch": {"broadcaster": {"userId": "1", "login": "streamer", "displayName": "Streamer",
                                             "token": {"accessToken": "fake", "expiresAt": 4102444800}}}}
        path = Path(folder) / "fixture.json"
        path.write_text(json.dumps(config))
        env = dict(os.environ, DISPLAY=":99", STREAMERZ_DEV="1", STREAMERZ_DEV_PORT=str(smoke.PORT), XDG_CONFIG_HOME=folder)
        env.pop("WAYLAND_DISPLAY", None)
        log = (args.out / "chat-run.log").open("w")
        app = subprocess.Popen([str(args.bin), "--config", str(path)], env=env, stdout=log, stderr=log)
        try:
            ws = None
            deadline = time.monotonic() + 30
            while ws is None and time.monotonic() < deadline:
                try:
                    ws = smoke.Ws(expected_name="ui-shot")
                except OSError:
                    time.sleep(0.2)
            if ws is None:
                raise SystemExit("the app did not start; see " + str(args.out / "chat-run.log"))

            def ui(command):
                reply = ws.ask({"request": "StreamerzUi", "id": "shot", "do": command})
                return reply.get("result", reply.get("error", ""))

            for platform in ("twitch", "kick", "youtube", "tiktok"):
                ws.ask({"request": "SimulateChatConnection", "platform": platform, "connected": True, "id": "c"})
            if args.view:
                ws.ask({"request": "StreamerzChat", "op": "view", "view": args.view, "id": "v"})
            # Emotes of several shapes, in the picture cache under made-up addresses (nothing is downloaded).
            from PIL import Image, ImageDraw
            import hashlib
            shapes = {"WIDE": (112, 28, (220, 60, 60)), "SQUARE": (56, 56, (60, 200, 90)), "TALL": (28, 56, (70, 120, 240))}
            pairs = []
            import glob
            # A dev run keeps its settings and cache in its own temporary folder: the newest one is ours.
            dev_dirs = sorted(glob.glob(os.path.join(tempfile.gettempdir(), "streamerz-dev-*")), key=os.path.getmtime)
            for name, (w, h, colour) in shapes.items():
                url = f"https://emotes.test/{name}.png"
                folder_img = Path(dev_dirs[-1] if dev_dirs else folder) / "cache" / "img"
                folder_img.mkdir(parents=True, exist_ok=True)
                image = Image.new("RGBA", (w, h), colour + (255,))
                ImageDraw.Draw(image).rectangle([0, 0, w - 1, h - 1], outline=(255, 255, 255, 255))
                image.save(folder_img / (hashlib.sha256(url.encode()).hexdigest()[:24] + ".png"))
                pairs.append([name, url])
            for platform, user, role, text in MESSAGES:
                ws.ask({"request": "InjectChat", "platform": platform, "user": user, "role": role, "text": text, "id": "m"})
            for user, args_of in (("guest", SHARED), ("stranger", UNKNOWN)):
                ws.ask({"request": "InjectChat", "platform": "twitch", "user": user, "role": "viewer",
                        "text": "hello from another channel", "args": args_of, "id": "s"})
            ws.ask({"request": "InjectChat", "platform": "twitch", "user": "emoter", "role": "viewer",
                    "text": "look WIDE then SQUARE and TALL end", "emotes": pairs, "id": "e1"})
            ws.ask({"request": "InjectChat", "platform": "twitch", "user": "regular", "role": "viewer",
                    "text": "SQUARE SQUARE", "emotes": pairs, "id": "e4"})
            ws.ask({"request": "InjectChat", "platform": "twitch", "user": "giant", "role": "viewer",
                    "text": "SQUARE SQUARE", "emotes": pairs,
                    "args": {"messageType": "power_ups_gigantified_emote"}, "id": "e2"})
            ws.ask({"request": "InjectChat", "platform": "twitch", "user": "giantwide", "role": "viewer",
                    "text": "wide WIDE", "emotes": pairs,
                    "args": {"messageType": "power_ups_gigantified_emote"}, "id": "e3"})
            for number in range(args.lines):
                ws.ask({"request": "InjectChat", "platform": "twitch", "user": f"user{number % 7}", "role": "viewer",
                        "text": f"message number {number}", "id": "m"})
            time.sleep(2)
            window = None
            for _ in range(50):
                found = subprocess.run(["xdotool", "search", "--onlyvisible", "--name", "Streamerz"], env=env,
                                       capture_output=True, text=True).stdout.split()
                if found:
                    window = found[0]
                    break
                time.sleep(0.2)
            if window:
                subprocess.run(["xdotool", "windowsize", "--sync", window, str(width), str(height)], env=env)
                # No window manager gives it focus: an unfocused window keeps its animated pictures still.
                subprocess.run(["xdotool", "windowfocus", window], env=env)
            print("page", ui("page Chat"))
            if args.down:
                ws.ask({"request": "SimulateChatConnection", "platform": args.down, "connected": False, "id": "d"})
            for _ in range(100):
                if ui("pageready") == "true":
                    break
                time.sleep(0.05)
            time.sleep(1)
            print(ui("shot " + str(args.out / f"chat-{args.size}.png")))
            # A message that arrives while the page is open streams in.
            ws.ask({"request": "InjectChat", "platform": "kick", "user": "gabi", "role": "viewer", "text": "streamed in live", "id": "m"})
            if args.fade:
                time.sleep(args.fade / 4000)
                print(ui("shot " + str(args.out / f"chat-fading-{args.size}.png")))
            time.sleep(max(1, args.fade / 1000 + 0.5))
            print(ui("shot " + str(args.out / f"chat-live-{args.size}.png")))
            if args.picker:
                button = [e for e in json.loads(ui("bounds Emotes & emoji")) if e.get("enabled", True)]
                if button:
                    b = button[0]
                    subprocess.run(["xdotool", "mousemove", str(round(b["x"] + b["w"] / 2)), str(round(b["y"] + b["h"] / 2)), "click", "1"], env=env)
                    # The catalogs take a few seconds to come.
                    time.sleep(12)
                    print(ui("shot " + str(args.out / f"chat-picker-open-{args.size}.png")))
                    for label in ("7TV", "Emoji"):
                        tab = [e for e in json.loads(ui("bounds " + label)) if e.get("label") == label]
                        if not tab:
                            print("no tab", label)
                            continue
                        t = tab[0]
                        subprocess.run(["xdotool", "mousemove", str(round(t["x"] + t["w"] / 2)), str(round(t["y"] + t["h"] / 2)), "click", "1"], env=env)
                        time.sleep(4)
                        print(ui("shot " + str(args.out / f"chat-picker-{label.lower()}-{args.size}.png")))
                        # Animated emotes play: a moment later, the same list differs.
                        time.sleep(0.4)
                        print(ui("shot " + str(args.out / f"chat-picker-{label.lower()}-later-{args.size}.png")))
                    subprocess.run(["xdotool", "key", "Escape"], env=env)
                    time.sleep(0.5)
                else:
                    print("no emote button found")
            if args.type:
                boxes = [e for e in json.loads(ui("bounds Send a message")) if e.get("enabled", True)]
                if boxes:
                    subprocess.run(["xdotool", "mousemove", str(round(boxes[0]["x"] + 20)), str(round(boxes[0]["y"] + boxes[0]["h"] / 2)), "click", "1"], env=env)
                    time.sleep(0.3)
                    subprocess.run(["xdotool", "type", "--delay", "60", args.type], env=env)
                    time.sleep(1.2)
                    print(ui("shot " + str(args.out / f"chat-typed-{args.size}.png")))
                    # A pick from the list goes in at the caret as a picture.
                    if args.pick:
                        button = [e for e in json.loads(ui("bounds Emotes & emoji")) if e.get("enabled", True)]
                        if button:
                            b = button[0]
                            subprocess.run(["xdotool", "mousemove", str(round(b["x"] + b["w"] / 2)), str(round(b["y"] + b["h"] / 2)), "click", "1"], env=env)
                            time.sleep(1)
                            subprocess.run(["xdotool", "type", "--delay", "60", args.pick], env=env)
                            time.sleep(1.5)
                            print(ui("shot " + str(args.out / f"chat-picker-{args.size}.png")))
                            search = json.loads(ui("bounds Search emotes"))
                            if search:
                                s = search[0]
                                # The first cell sits under the search box, the hint and the section title.
                                subprocess.run(["xdotool", "mousemove", str(round(s["x"] + 20)), str(round(s["y"] + s["h"] + 95)), "click", "1"], env=env)
                                time.sleep(1.2)
                                print(ui("shot " + str(args.out / f"chat-picked-{args.size}.png")))
                        else:
                            print("no emote button found")
                else:
                    print("no send box found")
            # Hover: an emote shows its picture large; a line shows its actions.
            options = json.loads(ui("bounds Options"))
            ox = round(options[0]["x"] + options[0]["w"] / 2 - 947) if options else 0
            oy = round(options[0]["y"] + options[0]["h"] / 2 - 22) if options else 0
            for name, point in (("emote", (372, 62)), ("line", (700, 140)), ("badge", (290, 140))):
                subprocess.run(["xdotool", "mousemove", str(point[0] + ox), str(point[1] + oy)], env=env)
                time.sleep(1.3)
                print(ui("shot " + str(args.out / f"chat-hover-{name}-{args.size}.png")))
            page = ws.ask({"request": "StreamerzCoreView", "domain": "chat", "id": "p"})
            first = page["chat"]["lines"][0]["seq"]
            print("card op:", json.dumps(ws.ask({"request": "StreamerzChat", "op": "card", "seq": first, "id": "k"}))[:300])
            # Click the first name: its card opens (the first line is Twitch's ana_dev).
            options = json.loads(ui("bounds Options"))
            dx = round(options[0]["x"] + options[0]["w"] / 2 - 947) if options else 0
            dy = round(options[0]["y"] + options[0]["h"] / 2 - 22) if options else 0
            names = [e for e in json.loads(ui("bounds ana_dev:")) if e.get("label", "").startswith("ana_dev")]
            if names:
                at = (round(names[0]["x"] + names[0]["w"] / 2), round(names[0]["y"] + names[0]["h"] / 2))
            else:
                at = (320 + dx, 62 + dy)
            subprocess.run(["xdotool", "mousemove", str(at[0]), str(at[1]), "click", "1"], env=env)
            time.sleep(2)
            print(ui("shot " + str(args.out / f"chat-card-{args.size}.png")))
            # Details swaps what they said for what actions get.
            more = [e for e in json.loads(ui("bounds Details")) if e["label"] == "Details" and e.get("enabled", True)]
            if more:
                subprocess.run(["xdotool", "mousemove", str(round(more[0]["x"] + more[0]["w"] / 2)), str(round(more[0]["y"] + more[0]["h"] / 2)), "click", "1"], env=env)
                time.sleep(0.5)
                print(ui("shot " + str(args.out / f"chat-card-details-{args.size}.png")))
            subprocess.run(["xdotool", "key", "Escape"], env=env)
            time.sleep(0.5)
            for _ in range(20):
                if json.loads(ui("bounds Options")):
                    break
                time.sleep(0.25)
            for label, name in (("Options", "chat-options"), ("Message all", "chat-message-all")):
                found = [e for e in json.loads(ui("bounds " + label)) if e["label"] == label and e.get("enabled", True)]
                if found:
                    e = found[0]
                    subprocess.run(["xdotool", "mousemove", str(round(e["x"] + e["w"] / 2)), str(round(e["y"] + e["h"] / 2)), "click", "1"], env=env)
                    time.sleep(1)
                    print(ui("shot " + str(args.out / f"{name}-{args.size}.png")))
                    subprocess.run(["xdotool", "key", "Escape"], env=env)
                    time.sleep(0.5)
        finally:
            app.terminate()
            try:
                app.wait(timeout=5)
            except subprocess.TimeoutExpired:
                app.kill()


if __name__ == "__main__":
    main()

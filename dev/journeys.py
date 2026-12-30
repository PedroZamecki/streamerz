#!/usr/bin/env python3
"""Walk Streamerz as a user, then review the pictures. See docs/JOURNEYS.md."""
import argparse
from concurrent.futures import ProcessPoolExecutor
from contextlib import ExitStack
from datetime import datetime
import json
from pathlib import Path
import sys
import traceback

ROOT = Path(__file__).resolve().parents[1]
sys.path.append(str(ROOT / "dev"))
from journeys import ai, chat, face, logs, make, report, studio, windows
from journeys.walk import Walk

JOURNEYS = {"shortcuts": windows.shortcuts, "abnt2": windows.abnt2, "first": studio.first, "overlay": studio.overlay, "outputs": studio.outputs, "outputs-pt": studio.outputs_pt, "command": chat.command, "windows": windows.windows,
            "windows-kinds": windows.kinds, "windows-recovery": windows.recovery, "styling": windows.styling, "styling-pt": windows.styling_pt}
JOURNEYS["chat-links"] = chat.links
JOURNEYS["chat-links-pt"] = chat.links_pt
JOURNEYS["tiktok-sending"] = chat.tiktok_sending
JOURNEYS["tiktok-refusing"] = chat.tiktok_refusing
JOURNEYS["tiktok-refusing-pt"] = chat.tiktok_refusing_pt
JOURNEYS["log"] = logs.log
JOURNEYS["log-pt"] = logs.log_pt
JOURNEYS["ai"] = ai.answers
JOURNEYS["ai-pt"] = ai.answers_pt
JOURNEYS.update(dict.fromkeys(("face", "face-absent", "face-open", "face-failure", "face-cancel"), face.face))
JOURNEYS["camera-timing"] = face.timing
JOURNEYS.update(dict.fromkeys(("make", "make-picture", "make-failure", "make-share"), make.make))


def run(name, binary, out, desktop):
    folder = out / name
    folder.mkdir(parents=True)
    result = dict(name=name, steps=[], errors=[])
    try:
        with ExitStack() as stack:
            w = Walk(stack, binary, folder, result, desktop)
            try:
                JOURNEYS[name](w)
                w.quit()
            except Exception:
                if w.step and not w.step["images"]:
                    w.picture()
                raise
    except Exception as error:
        result["errors"].insert(0, f"Step {len(result['steps'])}: {type(error).__name__}: {error}")
        (folder / "failure.txt").write_text(traceback.format_exc())
    report.sheet(folder, result)
    result["hash"] = report.digest(folder, result)
    report.write(folder / "result.json", json.dumps(result, indent=2))
    print(name, *result["errors"] or ["checks passed, awaiting review"], sep="\n  ", flush=True)
    return not result["errors"]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", type=Path, default=ROOT / "target/journeys")
    parser.add_argument("--bin", type=Path, default=ROOT / "target/fast/Streamerz")
    parser.add_argument("--jobs", type=int, default=3)
    parser.add_argument("--desktop", choices=["x11", "composite", "sway", "scaled", "hyprland"], default="x11")
    commands = parser.add_subparsers(dest="action", required=True)
    commands.add_parser("status")
    judge = commands.add_parser("judge")
    judge.add_argument("name", choices=JOURNEYS)
    judge.add_argument("choice", choices=["ok", "bad"])
    judge.add_argument("why")
    commands.add_parser("run").add_argument("names", nargs="*")
    args = parser.parse_args()
    if args.action == "judge":
        print(report.review(args.out, args.name, args.choice, args.why))
    elif args.action == "status":
        for name in JOURNEYS:
            print(name, report.review(args.out, name))
    else:
        names = list(dict.fromkeys(args.names or [name for name in JOURNEYS if make.ready(name)]))
        if set(names) - JOURNEYS.keys():
            parser.error("Choose from " + ", ".join(JOURNEYS))
        out = args.out.resolve() / datetime.now().strftime("%Y%m%d-%H%M%S-%f")
        print(out, flush=True)
        with ProcessPoolExecutor(max_workers=args.jobs) as pool:
            tasks = [pool.submit(run, name, args.bin.resolve(), out, args.desktop) for name in names]
            results = [task.result() for task in tasks]
        report.html(out)
        print(out / "index.html")
        return int(not all(results))


if __name__ == "__main__":
    sys.exit(main())

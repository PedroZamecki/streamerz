"""Keep the review separate from the checks. A judgement belongs to these exact pixels."""
import hashlib
from html import escape
import json
import textwrap

from PIL import Image, ImageDraw, ImageFont


def write(path, data):
    tmp = path.with_suffix(".tmp")
    tmp.write_text(data)
    tmp.replace(path)


def digest(folder, result):
    h = hashlib.sha256(json.dumps(result["steps"], sort_keys=True).encode())
    for step in result["steps"]:
        for name in step["images"]:
            h.update((folder / name).read_bytes())
    h.update((folder / "sheet.png").read_bytes())
    return h.hexdigest()


def sheet(folder, result):
    steps = result["steps"]
    canvas = Image.new("RGB", (1100, 60 + 438 * max(1, (len(steps) + 1) // 2)), "#16181d")
    draw = ImageDraw.Draw(canvas)
    title, body = [ImageFont.load_default(size=size) for size in (19, 15)]
    draw.text((16, 16), result["name"], "#a8ddff", font=title)
    for i, step in enumerate(steps):
        x, y = 16 + i % 2 * 550, 60 + i // 2 * 438
        draw.text((x, y), f"{i+1}. {step['do']}", "white", font=title)
        draw.multiline_text((x, y+29), textwrap.fill(step["see"], 61), "#bbd3e5", font=body)
        files = step["images"]
        burst = len(files) > 1
        for n, name in enumerate(files):
            w, h = (171, 116) if burst else (518, 360)
            with Image.open(folder / name) as pic:
                pic.thumbnail((w, h))
                canvas.paste(pic, (x+n%3*(w+2), y+70+n//3*(h+2)))
    canvas.save(folder / "sheet.png")


def html(run):
    rows = ["""<!doctype html><meta charset=utf-8><title>Streamerz journeys</title>
<style>body{font:16px/1.45 system-ui;margin:3% 5%;background:#15161b;color:#eee}
section{display:grid;grid-template-columns:26% 72%;gap:2%;border-top:1px solid #444;padding:16px 0}
img{width:100%} .burst img{width:33%} a,b{color:#ade0ff}pre{white-space:pre-wrap;color:#ffb1a5}
h2{margin-top:3em}p{overflow-wrap:anywhere}</style><h1>Streamerz journeys</h1>"""]
    for path in sorted(run.glob("*/result.json")):
        r = json.loads(path.read_text())
        name = r["name"]
        verdict = r.get("verdict", {})
        words = escape(verdict.get("why", ""))
        rows.append(f'<h2 id="{name}">{name}</h2><a href="{name}/sheet.png">Contact sheet</a>'
                    f'<p>Visual verdict <b>{verdict.get("choice", "____________")}</b> {words}</p>')
        rows.append("<pre>" + escape("\n".join(r["errors"])) + "</pre>")
        for i, s in enumerate(r["steps"], 1):
            rows.append(f'<section><div><b>{i}. {escape(s["do"])}</b><p>{escape(s["see"])}</p>'
                        f'{s.get("ms", "")}</div><div class="{"burst" if len(s["images"]) > 1 else ""}">')
            for pic in s["images"]:
                rows.append(f'<a href="{name}/{pic}"><img loading="lazy" src="{name}/{pic}"></a>')
            rows.append("</div></section>")
    write(run / "index.html", "\n".join(rows))


def review(root, name, choice=None, why=None):
    paths = sorted(root.glob(f"*/{name}/result.json"), reverse=True)
    if not paths:
        if choice:
            raise SystemExit(f"Run {name} first")
        return "never run"
    path = paths[0]
    result = json.loads(path.read_text())
    if not result["steps"] or not all(s["images"] for s in result["steps"]):
        return "incomplete"
    try:
        current = digest(path.parent, result)
    except FileNotFoundError:
        return "missing pictures"
    if choice:
        if not why.strip() or result["hash"] != current:
            raise SystemExit("Give a reason and use the original pictures")
        result["verdict"] = dict(choice=choice, why=why, hash=current)
        write(path, json.dumps(result, indent=2))
        html(path.parents[1])
    verdict = result.get("verdict")
    if not verdict:
        verdict = next((v for p in paths[1:] if (v := json.loads(p.read_text()).get("verdict"))), None)
    if not verdict:
        state = "never judged"
    elif verdict["hash"] != current:
        state = "changed since judgement"
    else:
        state = verdict["choice"] + " - " + verdict["why"]
    return ("FAILED checks, " if result["errors"] else "") + state

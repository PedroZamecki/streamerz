"""Makes the fonts overlays can use without installing them: assets/overlays/fonts, from Google Fonts at a fixed commit.

    python3 -m venv /tmp/fonts && /tmp/fonts/bin/pip install fonttools brotli && /tmp/fonts/bin/python -P dev/fonts.py

Each one keeps Latin letters only, so a page loads some 25 KB. A font whose licence reserves its name is kept whole:
the Open Font License lets it be compressed, not changed, under that name. After adding one here, add it to
src/core/fonts.rs too: a test compares both lists.
"""
import concurrent.futures, pathlib, re, sys, tempfile, urllib.parse, urllib.request

from fontTools import subset
from fontTools.ttLib import TTFont
from fontTools.varLib import instancer

RAW = "https://raw.githubusercontent.com/google/fonts/ba5b6e57f9ba58c967fbe54dafb5eaa12fcc77c9/"
OUT = pathlib.Path(__file__).parent.parent / "assets/overlays/fonts"
# Name: (folder, file, axes to fix or to limit).
FONTS = {
    "DynaPuff": ("ofl/dynapuff", "DynaPuff[wdth,wght].ttf", {"wdth":100}),
    "Titan One": ("ofl/titanone", "TitanOne-Regular.ttf", {}),
    "Lilita One": ("ofl/lilitaone", "LilitaOne-Regular.ttf", {}),
    "Chewy": ("apache/chewy", "Chewy-Regular.ttf", {}),
    "Caveat Brush": ("ofl/caveatbrush", "CaveatBrush-Regular.ttf", {}),
    "Reenie Beanie": ("ofl/reeniebeanie", "ReenieBeanie.ttf", {}),
    "Covered By Your Grace": ("ofl/coveredbyyourgrace", "CoveredByYourGrace.ttf", {}),
    "Permanent Marker": ("apache/permanentmarker", "PermanentMarker-Regular.ttf", {}),
    "Mansalva": ("ofl/mansalva", "Mansalva-Regular.ttf", {}),
    "Special Elite": ("apache/specialelite", "SpecialElite-Regular.ttf", {}),
    "Courier Prime": ("ofl/courierprime", "CourierPrime-Regular.ttf", {}),
    "Bowlby One": ("ofl/bowlbyone", "BowlbyOne-Regular.ttf", {}),
    "Bungee": ("ofl/bungee", "Bungee-Regular.ttf", {}),
    "Knewave": ("ofl/knewave", "Knewave-Regular.ttf", {}),
    "Grenze Gotisch": ("ofl/grenzegotisch", "GrenzeGotisch[wght].ttf", {"wght":(400,800)}),
    "Jacquard 24": ("ofl/jacquard24", "Jacquard24-Regular.ttf", {}),
    "IM Fell English": ("ofl/imfellenglish", "IMFeENrm28P.ttf", {}),
    "IM Fell English Italic": ("ofl/imfellenglish", "IMFeENit28P.ttf", {}),
    "Cinzel Decorative": ("ofl/cinzeldecorative", "CinzelDecorative-Bold.ttf", {}),
    "Jersey 10": ("ofl/jersey10", "Jersey10-Regular.ttf", {}),
    "Silkscreen": ("ofl/silkscreen", "Silkscreen-Regular.ttf", {}),
    "VT323": ("ofl/vt323", "VT323-Regular.ttf", {}),
    "Damion": ("ofl/damion", "Damion-Regular.ttf", {}),
    "Yellowtail": ("apache/yellowtail", "Yellowtail-Regular.ttf", {}),
    "Monoton": ("ofl/monoton", "Monoton-Regular.ttf", {}),
    "Limelight": ("ofl/limelight", "Limelight-Regular.ttf", {}),
    "Fraunces": ("ofl/fraunces", "Fraunces[SOFT,WONK,opsz,wght].ttf", {"SOFT":100,"WONK":1,"opsz":72,"wght":(400,900)}),
    "Fraunces Italic": ("ofl/fraunces", "Fraunces-Italic[SOFT,WONK,opsz,wght].ttf", {"SOFT":100,"WONK":1,"opsz":72,"wght":(400,900)}),
    "Gloock": ("ofl/gloock", "Gloock-Regular.ttf", {}),
    "Rye": ("ofl/rye", "Rye-Regular.ttf", {}),
    "Creepster": ("ofl/creepster", "Creepster-Regular.ttf", {}),
    "Barlow Condensed": ("ofl/barlowcondensed", "BarlowCondensed-SemiBold.ttf", {}),
    "Gabarito": ("ofl/gabarito", "Gabarito[wght].ttf", {}),
    "Nunito": ("ofl/nunito", "Nunito[wght].ttf", {"wght":(400,900)}),
}
LETTERS = [*range(0x20, 0x7F), *range(0xA0, 0x180), 0x2018, 0x2019, 0x201C, 0x201D, 0x2022, 0x2026, 0x20AC, 0x2122, 0x2212]
LETTERS += [0x2013, 0x2014]  # dashes in what viewers write


def get(path):
    request = urllib.request.Request(RAW + urllib.parse.quote(path), headers={"User-Agent": "overlay-fonts/1.0"})
    return urllib.request.urlopen(request, timeout=40).read()


def make(item):
    name, (folder, file, axes) = item
    licence = get(folder + ("/OFL.txt" if folder.startswith("ofl") else "/LICENSE.txt")).decode("utf-8", "replace")
    with tempfile.TemporaryDirectory() as tmp:
        path = pathlib.Path(tmp) / "font.ttf"
        path.write_bytes(get(folder + "/" + file))
        font = TTFont(path)
        copyright = font["name"].getDebugName(0) or ""
        reserved = re.search("with reserved font name", licence, re.I)
        if reserved and axes:
            sys.exit(f"{name}: its name is reserved, so its axes can't be changed")
        if axes:
            instancer.instantiateVariableFont(font, axes).save(path)
            font = TTFont(path)
        if not reserved:
            options = subset.Options()
            options.layout_features, options.hinting = ["*"], False
            options.name_IDs = [0, 1, 2, 3, 4, 5, 6, 13, 14]
            cut = subset.Subsetter(options)
            cut.populate(unicodes=LETTERS)
            cut.subset(font)
        font.flavor = "woff2"
        out = OUT / (re.sub(r"\W+", "-", name.lower()) + ".woff2")
        font.save(out)
    return name, copyright, licence, out.stat().st_size


if __name__ == "__main__":
    OUT.mkdir(parents=True, exist_ok=True)
    with concurrent.futures.ThreadPoolExecutor(6) as pool:
        made = list(pool.map(make, FONTS.items()))
    # Each licence once, under the fonts it covers.
    texts = {}
    for name, copyright, licence, size in made:
        print(f"{name:26}{size / 1024:6.1f} KB")
        body = licence[licence.index("This Font Software is licensed"):] if "This Font Software is licensed" in licence else licence
        first = licence.split("This Font Software is licensed")[0].strip() if body != licence else copyright
        texts.setdefault("Apache License 2.0" if body == licence else "SIL Open Font License 1.1", [body, []])[1].append(f"{name}: {' '.join(first.split())}")
    (OUT / "LICENSES.txt").write_text("\n\n".join(f"{kind}\n\n" + "\n".join(names) + "\n\n" + body.strip() for kind, (body, names) in texts.items()) + "\n")
    print(sum(size for *_, size in made) // 1024, "KB in all")

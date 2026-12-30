"""Builds the docs pages into dist/site: the story page and the repository's docs as HTML. The folder goes to /bevy/bevywolf/.

    pip install markdown
    python tools/site/build.py

The pages hold text, pictures from tools/site/shots and the one picture listed below. The pictures in shots are
screenshots of BevyWolf running and pictures that show how the graphics were made better: comparisons, output computed
by the converters on a PC, trial redrawings and the original art. The game graphics in them belong to id Software. No
game data, converted data or model files go into the pages.

In the Markdown files a picture is an ordinary relative link to its file, which GitHub shows too; here the link is
turned to the copy beside the pages. The front page names them as shots/<file>.
"""
import html
import re
import shutil
import sys
from pathlib import Path

import markdown

ROOT = Path(__file__).resolve().parents[2]
HERE = Path(__file__).resolve().parent
OUT = ROOT / "dist" / "site"
GITHUB = "https://github.com/kblood/BevyWolf/blob/main/"

# source, page, name in the menu
PAGES = [
    ("README.md", "readme.html", "Overview"),
    ("docs/GRAPHICS.md", "graphics.html", "Graphics"),
    ("docs/DUEL.md", "duel.html", "Duel"),
    ("docs/VR.md", "vr.html", "Headset"),
    ("docs/FIGURES.md", "figures.html", "Figures"),
    ("docs/BUILDER.md", "builder.html", "Builder"),
    ("docs/DEMO.md", "kits.html", "Shareware kits"),
    ("c64/README.md", "c64.html", "Commodore 64"),
    ("docs/C64-TITLE.md", "c64-title.html", "C64 title picture"),
    ("docs/C64-HUD.md", "c64-hud.html", "C64 face and bar"),
    ("a500/README.md", "a500.html", "Amiga 500"),
    ("a1200/README.md", "a1200.html", "Amiga 1200"),
    ("docs/AMIGA.md", "amiga.html", "Amiga 4000"),
    ("docs/OPL2-SPEC.md", "opl2.html", "FM sound"),
    ("tools/MUSIC.md", "music.html", "Music"),
    ("docs/PORTS.md", "ports.html", "Other ports"),
]
# A picture of the project owner's own artwork, from Bevy Retro; it goes beside the front page.
PICTURES = ["picture-fit-town.png"]
# Screenshots and comparison pictures. Every PNG here is published, so put nothing else in the folder.
SHOTS = HERE / "shots"


def link(target, source):
    """A link in a repository file, as seen from the built pages."""
    if re.match(r"^(https?:|mailto:|#)", target):
        return target
    path, _, anchor = target.partition("#")
    found = (source.parent / path).resolve()
    anchor = "#" + anchor if anchor else ""
    for src, page, _ in PAGES:
        if found == (ROOT / src).resolve():
            return page + anchor
    if found.parent == SHOTS:
        return "../shots/" + found.name + anchor
    if found.parent == HERE and found.name in PICTURES:
        return "../" + found.name + anchor
    try:
        return GITHUB + found.relative_to(ROOT).as_posix() + anchor
    except ValueError:
        return target


def slug(value, separator):
    """Anchors as GitHub makes them, so that links written for GitHub work here too."""
    return re.sub(r"[^\w\- ]", "", value.lower()).replace(" ", separator)


def enlargeable(body):
    """A picture that is not already a link leads to itself, as it does on GitHub."""
    return re.sub(r'(<a\b[^>]*>\s*)?(<img\b[^>]*?\bsrc="([^"]*)"[^>]*>)',
                  lambda m: m[0] if m[1] else f'<a href="{m[3]}">{m[2]}</a>', body)


def picture_grid(body):
    """A table of pictures, a row of names over each row of pictures, becomes pictures with captions: unlike the columns
    of a table they can be put one above the other on a narrow screen."""
    def grid(table):
        rows = [re.findall(r"<t[hd]\b[^>]*>(.*?)</t[hd]>", row, re.S) for row in re.findall(r"<tr>(.*?)</tr>", table[0], re.S)]
        names, pictures = rows[0::2], rows[1::2]
        if len(rows) % 2 or not all("<img" in cell for row in pictures for cell in row):
            return table[0]
        figures = "".join(f"<figure>{picture}<figcaption>{re.sub('</?strong>', '', name)}</figcaption></figure>"
                          for above, below in zip(names, pictures) for name, picture in zip(above, below))
        return f'<div class="shots{" three" if len(rows[0]) == 3 else ""}">{figures}</div>'
    return re.sub(r"<table>.*?</table>", grid, body, flags=re.S)


def page(title, body, current):
    menu = "".join(f'<a href="{p}"{" class=here" if p == current else ""}>{html.escape(n)}</a>' for _, p, n in PAGES)
    return f"""<!DOCTYPE html>
<html lang="en">
<head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>{html.escape(title)} · BevyWolf docs</title><link rel="stylesheet" href="../site.css"></head>
<body><header><a class="home" href="../">BevyWolf</a><nav>{menu}</nav></header>
<main>{body}</main></body></html>
"""


def main():
    if OUT.exists():
        shutil.rmtree(OUT)
    (OUT / "docs").mkdir(parents=True)
    missing = []
    for src, name, title in PAGES:
        source = ROOT / src
        if not source.exists():
            missing.append(src)
            continue
        body = markdown.markdown(source.read_text(encoding="utf-8"), extensions=["tables", "fenced_code", "toc", "sane_lists"],
                                 extension_configs={"toc": {"slugify": slug}})
        body = re.sub(r'(href|src)="([^"]*)"', lambda m: f'{m[1]}="{html.escape(link(html.unescape(m[2]), source))}"', body)
        body = picture_grid(enlargeable(body))
        body = body.replace("<table>", '<div class="table"><table>').replace("</table>", "</table></div>")
        (OUT / "docs" / name).write_text(page(title, body, name), encoding="utf-8")
    shutil.copy(OUT / "docs" / "readme.html", OUT / "docs" / "index.html")
    for name in PICTURES:
        shutil.copy(HERE / name, OUT / name)
    (OUT / "shots").mkdir()
    for shot in sorted(SHOTS.glob("*.png")):
        shutil.copy(shot, OUT / "shots" / shot.name)
    shutil.copy(HERE / "story.html", OUT / "index.html")
    shutil.copy(HERE / "site.css", OUT / "site.css")
    shutil.copy(HERE / "project.md", OUT / "project.md")  # the card on the front page of /bevy/

    # every link between the pages has to lead somewhere, and every picture has to be a file that came along
    broken = []
    images = 0
    for file in OUT.rglob("*.html"):
        text = file.read_text(encoding="utf-8")
        for target in re.findall(r'(?:href|src)="([^"]*)"', text):
            path = target.split("#")[0]
            if path and not re.match(r"^(https?:|mailto:|data:)", path) and not (file.parent / path).exists():
                broken.append(f"{file.relative_to(OUT)} -> {target}")
        # A picture from elsewhere is an error too: a mistyped path to a shot would otherwise turn into a GitHub address.
        for target in re.findall(r'<img\b[^>]*?\bsrc="([^"]*)"', text):
            images += 1
            picture = file.parent / target
            if re.match(r"^(https?:|data:|//)", target) or not (picture.is_file() and picture.stat().st_size):
                broken.append(f"{file.relative_to(OUT)} -> picture {target}")
    for line in missing:
        print("missing:", line)
    for line in broken:
        print("broken link:", line)
    print(len(list(OUT.rglob("*.html"))), "pages and", images, "pictures on them, in", OUT)
    sys.exit(1 if missing or broken else 0)


if __name__ == "__main__":
    main()

"""Builds the docs pages into dist/site: the story page and the repository's docs as HTML. The folder goes to /bevy/bevywolf/.

    pip install markdown
    python tools/site/build.py

No game data and no pictures made from it go into the pages: only text and the pictures listed below.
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
    ("docs/DUEL.md", "duel.html", "Duel"),
    ("docs/VR.md", "vr.html", "Headset"),
    ("docs/FIGURES.md", "figures.html", "Figures"),
    ("docs/BUILDER.md", "builder.html", "Builder"),
    ("docs/DEMO.md", "kits.html", "Shareware kits"),
    ("c64/README.md", "c64.html", "Commodore 64"),
    ("docs/C64-TITLE.md", "c64-title.html", "C64 title picture"),
    ("a500/README.md", "a500.html", "Amiga 500"),
    ("a1200/README.md", "a1200.html", "Amiga 1200"),
    ("docs/AMIGA.md", "amiga.html", "Amiga 4000"),
    ("docs/OPL2-SPEC.md", "opl2.html", "FM sound"),
    ("tools/MUSIC.md", "music.html", "Music"),
    ("docs/PORTS.md", "ports.html", "Other ports"),
]
# Pictures that may be shown: the project owner's own artwork, from Bevy Retro.
PICTURES = ["picture-fit-town.png"]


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
    try:
        return GITHUB + found.relative_to(ROOT).as_posix() + anchor
    except ValueError:
        return target


def slug(value, separator):
    """Anchors as GitHub makes them, so that links written for GitHub work here too."""
    return re.sub(r"[^\w\- ]", "", value.lower()).replace(" ", separator)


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
        body = body.replace("<table>", '<div class="table"><table>').replace("</table>", "</table></div>")
        (OUT / "docs" / name).write_text(page(title, body, name), encoding="utf-8")
    shutil.copy(OUT / "docs" / "readme.html", OUT / "docs" / "index.html")
    for name in PICTURES:
        shutil.copy(HERE / name, OUT / name)
    shutil.copy(HERE / "story.html", OUT / "index.html")
    shutil.copy(HERE / "site.css", OUT / "site.css")
    shutil.copy(HERE / "project.md", OUT / "project.md")  # the card on the front page of /bevy/

    # every link between the pages has to lead somewhere
    broken = []
    for file in OUT.rglob("*.html"):
        for target in re.findall(r'(?:href|src)="([^"]*)"', file.read_text(encoding="utf-8")):
            path = target.split("#")[0]
            if path and not re.match(r"^(https?:|mailto:|data:)", path) and not (file.parent / path).exists():
                broken.append(f"{file.relative_to(OUT)} -> {target}")
    for line in missing:
        print("missing:", line)
    for line in broken:
        print("broken link:", line)
    print(len(list(OUT.rglob("*.html"))), "pages in", OUT)
    sys.exit(1 if missing or broken else 0)


if __name__ == "__main__":
    main()

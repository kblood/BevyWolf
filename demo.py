"""Package source kits or build a local copy from DOS shareware or registered data."""
import argparse
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile
import zipfile

ROOT = Path(__file__).resolve().parent
SYSTEMS = ("a500", "a1200", "a4000", "c64")
FILES = "MAPHEAD GAMEMAPS VSWAP VGAHEAD VGADICT VGAGRAPH AUDIOHED AUDIOT".split()


def sources(system):
    # Explicit source allowlist. Never walk assets, build trees or installed games.
    patterns = ["LICENSE", "demo.py", "docs/DEMO.md", "docs/LICENSING.md",
                "docs/OPL2-SPEC.md", "docs/PORTS.md", "docs/BUILDER.md",
                "crates/wolf-core/Cargo.toml", "crates/wolf-core/src/**/*.rs"]
    if system == "a4000":
        patterns += ["amiga/Cargo.toml", "amiga/Cargo.lock", "src/**/*.rs", "docs/AMIGA.md",
                     "Cargo.toml", "Cargo.lock"]
    else:
        converter = "c64" if system == "c64" else "a500"
        patterns += [f"{system}/build.py", f"{system}/README.md",
                     f"{converter}/convert/Cargo.toml", f"{converter}/convert/Cargo.lock",
                     f"{converter}/convert/src/**/*.rs"]
        if system == "c64":
            patterns += ["c64/disk.py", "c64/asm/*.s", "c64/asm/*.cfg"]
        else:
            patterns += ["m68k/rules.h", f"{system}/src/*.c", f"{system}/src/*.h",
                         f"{system}/src/*.S", f"{system}/src/link.ld", "a1200/src/amiga.h"]
    files = set()
    for pattern in patterns:
        matches = list(ROOT.glob(pattern))
        if not matches:
            raise SystemExit(f"Missing source for {system}: {pattern}")
        files.update(matches)
    # A README with pictures takes them along, so that its picture links work in the kit. Only from the published folder.
    for file in [f for f in files if f.suffix == ".md"]:
        for target in re.findall(r"!\[[^\]]*\]\(([^)\s]+)\)", file.read_text(encoding="utf-8")):
            picture = (file.parent / target).resolve()
            if picture.parent == ROOT / "tools/site/shots" and picture.suffix == ".png":
                if not picture.is_file():
                    raise SystemExit(f"Missing picture for {system}: {target}")
                files.add(picture)
    return sorted(files)


def kit(system, dest):
    path = dest / f"BevyWolf-{system}-WL1-source.zip"
    with zipfile.ZipFile(path, "w", zipfile.ZIP_DEFLATED) as archive:
        for file in sources(system):
            archive.write(file, file.relative_to(ROOT).as_posix())
        archive.writestr("START.txt", f"BevyWolf {system.upper()} shareware build kit\n"
                         f"Read docs/DEMO.md first. No game data included.\n"
                         "For project history and the multi-system builder see https://github.com/kblood/BevyWolf\n"
                         f'python demo.py {system} --data "path/to/shareware"\n')
    print(path)


def build(system, data, dest, edition="WL1"):
    floors = {"WL1": 10, "WL6": 60}[edition]
    found = {}
    for path in data.iterdir():
        name = path.name.upper()
        if path.is_file() and name.endswith("." + edition):
            if name in found:
                raise SystemExit(f"Duplicate input: {name}")
            found[name] = path
    names = [name + "." + edition for name in FILES]
    missing = [n for n in names if n not in found or not found[n].stat().st_size]
    if missing:
        raise SystemExit("Missing or empty game files: " + ", ".join(missing))
    out = dest / f"BevyWolf-{system}-{edition}"
    if out.exists():
        raise SystemExit(f"Choose another --output folder to preserve {out}")
    with tempfile.TemporaryDirectory(prefix="bw-demo-") as directory:
        work = Path(directory)
        for file in sources(system):
            target = work / file.relative_to(ROOT)
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(file, target)
        assets = work / "amiga/assets"
        assets.mkdir(parents=True)
        for name in names:
            shutil.copyfile(found[name], assets / name)
        if system == "a4000":
            manifest = work / "amiga/Cargo.toml"
            text = manifest.read_text(encoding="utf-8")
            for repo, key in (("bevy-retro", "BEVY_RETRO"), ("rust-amiga", "RETRO_AMIGA")):
                location = Path(os.environ.get(key, ROOT.parent / repo)).resolve()
                if not (location / "crates").is_dir():
                    raise SystemExit(f"Set {key} to the {repo} checkout")
                text = text.replace("C:/Devstuff/GameDev/" + repo, location.as_posix())
            manifest.write_text(text, encoding="utf-8")
            subprocess.run(["cargo", "run", "--release", "--locked", "-p", "bevywolf",
                            "--", "--data", str(assets), "--prepare-amiga-audio"], cwd=work, check=True)
            subprocess.run(["retro", "build", "amiga", "amiga"], cwd=work, check=True)
            product = work / "amiga/retro/amiga"
        else:
            subprocess.run([sys.executable, f"{system}/build.py", "--data", str(assets)], cwd=work, check=True)
            folder = work / system / "build"
            product = folder / "volume"
            if system == "c64":
                if f"FLOORS = {floors}" not in (folder / "data.inc").read_text().splitlines():
                    raise SystemExit(f"Expected {floors} floors for {edition}")
                product.mkdir()
                for name in ("bevywolf.crt", "bevywolf-gmod2.crt", "bevywolf-save.d64"):
                    shutil.copyfile(folder / name, product / name)
            elif {p.name for p in (product / "data").glob("floor*.dat")} != {f"floor{i:02}.dat" for i in range(floors)}:
                raise SystemExit(f"Expected {floors} floors for {edition}")
        shutil.copytree(product, out)
    print(out)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("system", choices=(*SYSTEMS, "kits"))
    parser.add_argument("--data", type=Path)
    parser.add_argument("--edition", choices=("WL1", "WL6"), default="WL1")
    parser.add_argument("--output", type=Path, default=ROOT / "dist/demo")
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    if args.system == "kits":
        for system in SYSTEMS:
            kit(system, args.output)
    elif not args.data or not args.data.is_dir():
        parser.error("--data must point to the DOS shareware folder")
    else:
        build(args.system, args.data, args.output, args.edition)

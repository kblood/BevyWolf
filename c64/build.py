"""Builds the C64 program from the user's own game data.

    python c64/build.py [--data <folder>] [--ca65 <folder with ca65 and ld65>]

The result is c64/build/bevywolf.prg. It holds converted game data: keep it to yourself."""

import argparse
import os
import pathlib
import shutil
import subprocess
import sys

here = pathlib.Path(__file__).resolve().parent
build = here / "build"


def tool(folder, name):
    found = shutil.which(name, path=folder) if folder else shutil.which(name)
    if not found:
        sys.exit(f"{name} not found: install cc65 and pass --ca65 or set CC65_BIN")
    return found


def run(*command):
    if subprocess.run([str(c) for c in command]).returncode:
        sys.exit("not built")


args = argparse.ArgumentParser()
args.add_argument("--data", default=str(here.parent / "amiga" / "assets"))
args.add_argument("--ca65", default=os.environ.get("CC65_BIN"))
args = args.parse_args()
build.mkdir(exist_ok=True)
run("cargo", "run", "--quiet", "--release", "--manifest-path", here / "convert" / "Cargo.toml", "--", args.data, build)
run(tool(args.ca65, "ca65"), "-g", "-I", build, "-o", build / "main.o", here / "asm" / "main.s")
run(tool(args.ca65, "ld65"), "-C", here / "asm" / "c64.cfg", "-m", build / "main.map", "-Ln", build / "main.lbl", "-o", build / "bevywolf.prg", build / "main.o")
print(f"c64/build/bevywolf.prg: {(build / 'bevywolf.prg').stat().st_size} bytes")

"""Builds the C64 cartridge from the user's own game data.

    python c64/build.py [--data <folder>] [--ca65 <folder with ca65 and ld65>]

The result is c64/build/bevywolf.crt (Magic Desk) and, when the game fits in 512 KB, c64/build/bevywolf-gmod2.crt:
the same banks behind a GMod2 header. They hold converted game data: keep them to yourself."""

import argparse
import os
import pathlib
import shutil
import struct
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


BANK = 8192
DATA_BANK = 8           # convert/src/rom.rs: the data begins here
IMAGE_BANK = 2          # asm/cart.s: the program, after the boot bank and the loader's
# CRT hardware types: VICE's and the Ultimate's numbers
MAGIC_DESK = 19
GMOD2 = 60


def banks_of(data, count, what):
    if len(data) > count * BANK:
        sys.exit(f"{what}: {len(data)} bytes, room for {count * BANK}")
    return data.ljust(count * BANK, b"\xff")


def cartridge(path, kind, image):
    """A .crt of 8 KB banks at $8000: EXROM low, GAME high."""
    head = b"C64 CARTRIDGE   " + struct.pack(">IHHBB6x", 0x40, 0x0100, kind, 0, 1) + b"BEVYWOLF".ljust(32, b"\0")
    with open(path, "wb") as file:
        file.write(head)
        for bank in range(len(image) // BANK):
            # flash
            file.write(b"CHIP" + struct.pack(">IHHHH", BANK + 16, 2, bank, 0x8000, BANK))
            file.write(image[bank * BANK:(bank + 1) * BANK])


args = argparse.ArgumentParser()
args.add_argument("--data", default=str(here.parent / "amiga" / "assets"))
args.add_argument("--ca65", default=os.environ.get("CC65_BIN"))
args = args.parse_args()
build.mkdir(exist_ok=True)
run("cargo", "run", "--quiet", "--release", "--manifest-path", here / "convert" / "Cargo.toml", "--", args.data, build)
run(tool(args.ca65, "ca65"), "-g", "-I", build, "-o", build / "main.o", here / "asm" / "main.s")
run(tool(args.ca65, "ld65"), "-C", here / "asm" / "c64.cfg", "-m", build / "main.map", "-Ln", build / "main.lbl", "-o", build / "bevywolf.bin", build / "main.o")

program = (build / "bevywolf.bin").read_bytes()
data = (build / "cart.bin").read_bytes()
image = banks_of((build / "bevywolf.bin.boot").read_bytes(), 1, "the boot bank")
image += banks_of((build / "bevywolf.bin.ovl").read_bytes(), 1, "the loader")
image += banks_of(program, DATA_BANK - IMAGE_BANK, "the program")
image += data
# a power of two of banks, all of them written: emulators and cartridges take the bank number's mask from that
banks = 64
while banks * BANK < len(image):
    banks *= 2
if banks > 128:
    sys.exit(f"{len(image)} bytes: more than a Magic Desk cartridge holds (1 MB)")
used = len(image)
image = image.ljust(banks * BANK, b"\xff")
cartridge(build / "bevywolf.crt", MAGIC_DESK, image)
gmod2 = build / "bevywolf-gmod2.crt"
if banks == 64:
    cartridge(gmod2, GMOD2, image)
else:
    gmod2.unlink(missing_ok=True)
print(f"program {len(program)} bytes, data {len(data)} bytes, {used} of {banks * BANK} used: c64/build/bevywolf.crt ({banks * BANK // 1024} KB)"
      + (" and bevywolf-gmod2.crt" if banks == 64 else ""))

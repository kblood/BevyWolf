"""Builds the C64 cartridge from the user's own game data.

    python c64/build.py [--data <folder>] [--ca65 <folder with ca65 and ld65>]
                        [--own-colours] [--title <png>] [--build-dir <folder>]

The result is c64/build/bevywolf.crt (Magic Desk) and, when the game fits in 512 KB, c64/build/bevywolf-gmod2.crt:
the same banks behind a GMod2 header. They hold converted game data: keep them to yourself."""

import argparse
import os
import pathlib
import shutil
import struct
import subprocess
import sys

from disk import empty_disk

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
EXTRA_BANK = 6          # asm/cart.s: the code that is copied elsewhere
# convert/src/main.rs (FACESPR_BANK, FACESPR_AT): the sprites over BJ's faces, in the room behind the program
FACE_SPRITES_AT = (5 - IMAGE_BANK) * BANK + 0x0a00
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
args.add_argument("--build-dir", type=pathlib.Path, default=build, help="separate output directory for an experimental build")
args.add_argument("--own-colours", action="store_true", help="on a C64 Ultimate: a title picture with 16 colours of its own, and the game's colours")
args.add_argument("--title", type=pathlib.Path, help="title picture to use instead of the game's: 320x200 PNG, two colours to a cell")
args = args.parse_args()
build = args.build_dir.resolve()


def make(folder, small):
    """The converted data and the program that goes with it: the bytes of a cartridge, and how many are used."""
    folder.mkdir(exist_ok=True)
    run("cargo", "run", "--quiet", "--release", "--manifest-path", here / "convert" / "Cargo.toml", "--", args.data, folder, *(["small"] if small else []), *(["own-colours"] if args.own_colours else []), *([f"title={args.title.resolve()}"] if args.title else []))
    run(tool(args.ca65, "ca65"), "-g", "-I", folder, "-o", folder / "main.o", here / "asm" / "main.s")
    run(tool(args.ca65, "ld65"), "-C", here / "asm" / "c64.cfg", "-m", folder / "main.map", "-Ln", folder / "main.lbl", "-o", folder / "bevywolf.bin", folder / "main.o")
    program = (folder / "bevywolf.bin").read_bytes()
    data = (folder / "cart.bin").read_bytes()
    image = banks_of((folder / "bevywolf.bin.boot").read_bytes(), 1, "the boot bank")
    image += banks_of((folder / "bevywolf.bin.ovl").read_bytes(), 1, "the loader")
    if len(program) > FACE_SPRITES_AT:
        sys.exit(f"the program: {len(program)} bytes, room for {FACE_SPRITES_AT} before the face sprites")
    image += banks_of(program.ljust(FACE_SPRITES_AT, b"\xff") + (folder / "faces.spr").read_bytes(), EXTRA_BANK - IMAGE_BANK, "the program")
    image += banks_of((folder / "bevywolf.bin.x").read_bytes(), 1, "the other code")
    image += banks_of((folder / "bevywolf.bin.m").read_bytes(), DATA_BANK - EXTRA_BANK - 1, "the front end")
    image += data
    # a power of two of banks, all of them written: emulators and cartridges take the bank number's mask from that
    banks = 64
    while banks * BANK < len(image):
        banks *= 2
    if banks > 128:
        sys.exit(f"{len(image)} bytes: more than a Magic Desk cartridge holds (1 MB)")
    print(f"program {len(program)} bytes, data {len(data)} bytes, {len(image)} of {banks * BANK} used")
    return image.ljust(banks * BANK, b"\xff"), banks


build.mkdir(parents=True, exist_ok=True)
image, banks = make(build, False)
cartridge(build / "bevywolf.crt", MAGIC_DESK, image)
empty_disk(build / "bevywolf-save.d64")
print(f"c64/build/bevywolf.crt: Magic Desk, {banks * BANK // 1024} KB")
if banks > 64:
    image, banks = make(build / "gmod2", True)
if banks > 64:
    sys.exit(f"{len(image)} bytes: too much for GMod2 even with less music")
cartridge(build / "bevywolf-gmod2.crt", GMOD2, image)
print("c64/build/bevywolf-gmod2.crt: GMod2, 512 KB")

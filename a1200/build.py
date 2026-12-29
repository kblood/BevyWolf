"""Builds the Amiga 1200 version from the user's own game data.

    python a1200/build.py [--data <folder>] [--gcc <folder with m68k-amiga-elf-gcc>] [--args "bench"] [--no-convert]

The result is a1200/build/volume: a bootable drawer (the program `bevywolf`, data/, s/startup-sequence). It holds
converted game data: keep it to yourself. The compiler is the one `cargo amiga setup` (rust-amiga) installs."""

import argparse
import os
import pathlib
import shutil
import struct
import subprocess
import sys

here = pathlib.Path(__file__).resolve().parent
build = here / "build"

args = argparse.ArgumentParser()
args.add_argument("--data", default=str(here.parent / "amiga" / "assets"))
args.add_argument("--gcc", default=os.environ.get("M68K_GCC_BIN", str(pathlib.Path.home() / ".cargo" / "amiga" / "gcc" / "bin")))
args.add_argument("--args", default="", help="arguments the startup-sequence gives the program")
args.add_argument("--no-convert", action="store_true", help="keep the data converted before")
args = args.parse_args()


def tool(name):
    for prefix in ("m68k-amiga-elf-", "m68k-elf-"):
        found = shutil.which(prefix + name, path=args.gcc) or shutil.which(prefix + name)
        if found:
            return found
    sys.exit(f"m68k-amiga-elf-{name} not found: run `cargo amiga setup` (rust-amiga) or pass --gcc")


def run(*command):
    if subprocess.run([str(c) for c in command]).returncode:
        sys.exit("not built")


def hunks(elf):
    """An AmigaDOS load file from the linked ELF: a code hunk, a BSS hunk and the places that need their addresses."""
    if elf[:6] != b"\x7fELF\x01\x02":
        sys.exit("not a big-endian ELF")
    shoff, = struct.unpack_from(">I", elf, 32)
    size, count, names = struct.unpack_from(">HHH", elf, 46)
    sections = [struct.unpack_from(">10I", elf, shoff + i * size) for i in range(count)]
    def name(s):
        start = sections[names][4] + s[0]
        return elf[start:elf.index(b"\0", start)].decode()
    by_name = {name(s): (i, s) for i, s in enumerate(sections)}
    text_index, text = by_name[".text"]
    bss_index, bss = by_name.get(".bss", (None, None))
    code = bytearray(elf[text[4]:text[4] + text[5]])
    relocations = {0: [], 1: []}
    for s in sections:
        if s[1] != 4 or s[7] != text_index:      # SHT_RELA for .text
            continue
        symbols = sections[s[6]]
        for at in range(s[4], s[4] + s[5], 12):
            offset, info, addend = struct.unpack_from(">IIi", elf, at)
            symbol, kind = info >> 8, info & 0xff
            _, value, _, _, _, shndx = struct.unpack_from(">IIIBBH", elf, symbols[4] + symbol * 16)
            if kind in (0, 4, 5, 6) or shndx == 0xfff1:     # none, relative, or an absolute address
                continue
            if kind != 1:
                sys.exit(f"relocation of type {kind} at {offset:#x}")
            where = offset - text[3]
            target = (value + addend) & 0xffffffff
            if shndx == bss_index:
                struct.pack_into(">I", code, where, (target - bss[3]) & 0xffffffff)
                relocations[1].append(where)
            elif shndx == text_index:
                struct.pack_into(">I", code, where, (target - text[3]) & 0xffffffff)
                relocations[0].append(where)
            else:
                sys.exit(f"a relocation into section {shndx}")
    while len(code) % 4:
        code.append(0)
    zeroes = (bss[5] + 3) // 4 if bss else 0
    out = bytearray(struct.pack(">7I", 0x3f3, 0, 2, 0, 1, len(code) // 4, zeroes))
    out += struct.pack(">2I", 0x3e9, len(code) // 4) + code
    out += struct.pack(">I", 0x3ec)
    for hunk, places in relocations.items():
        for start in range(0, len(places), 65000):
            part = places[start:start + 65000]
            out += struct.pack(f">{len(part) + 2}I", len(part), hunk, *part)
    out += struct.pack(">2I", 0, 0x3f2)
    out += struct.pack(">3I", 0x3eb, zeroes, 0x3f2)
    return bytes(out)


build.mkdir(exist_ok=True)
if not args.no_convert:
    run("cargo", "run", "--quiet", "--release", "--manifest-path", here.parent / "a500" / "convert" / "Cargo.toml", "--", "--a1200", args.data, build)

gcc = tool("gcc")
flags = ["-m68020", "-O2", "-ffreestanding", "-fno-ivopts", "-fno-delete-null-pointer-checks", "--param=min-pagesize=0",
         "-fomit-frame-pointer", "-fno-tree-loop-distribute-patterns", "-fno-common", "-Wall", "-I", build, "-DHEIGHT_SCALE=107"]
objects = []
for name in ("start.S", "kernel.S", "sys.c", "video.c", "sound.c", "game.c", "menu.c", "main.c"):
    obj = build / (name.replace(".", "_") + ".o")
    run(gcc, *flags, "-c", here / "src" / name, "-o", obj)
    objects.append(obj)
elf = build / "bevywolf.elf"
run(gcc, "-m68020", "-nostdlib", "-Wl,-q", "-Wl,-T," + str(here / "src" / "link.ld"), "-Wl,-e,start",
    "-Wl,-Map," + str(build / "bevywolf.map"), "-o", elf, *objects)
program = hunks(elf.read_bytes())

volume = build / "volume"
(volume / "s").mkdir(parents=True, exist_ok=True)
(volume / "data").mkdir(exist_ok=True)
(volume / "bevywolf").write_bytes(program)
(volume / "s" / "startup-sequence").write_bytes(("bevywolf " + args.args).strip().encode() + b"\n")
for file in (build / "data").iterdir():
    shutil.copy(file, volume / "data" / file.name)
total = sum(f.stat().st_size for f in (volume / "data").iterdir())
print(f"program {len(program)} bytes, data {total} bytes in a1200/build/volume")

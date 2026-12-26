"""Builds the Amiga 500 disk from the user's own game data.

    python a500/build.py [--data <folder>] [--floor N] [--gcc <folder with m68k-amiga-elf-gcc>]

The result is a500/build/bevywolf-a500.adf. It holds converted game data: keep it to yourself.
The compiler is the one `cargo amiga setup` (rust-amiga) installs; any m68k-elf GCC should do."""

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
args.add_argument("--floor", type=int, default=1)
args.add_argument("--gcc", default=os.environ.get("M68K_GCC_BIN", str(pathlib.Path.home() / ".cargo" / "amiga" / "gcc" / "bin")))
args.add_argument("--bench", action="store_true", help="a disk that starts with the measured run")
args = args.parse_args()


def tool(name):
    for prefix in ("m68k-amiga-elf-", "m68k-elf-"):
        found = shutil.which(prefix + name, path=args.gcc) or shutil.which(prefix + name)
        if found:
            return found
    sys.exit(f"m68k-amiga-elf-{name} not found: run `cargo amiga setup` (rust-amiga) or pass --gcc")


def run(*command, **more):
    if subprocess.run([str(c) for c in command], **more).returncode:
        sys.exit("not built")


def lz4(data):
    """An LZ4 block, closing with a run of literals (which may be empty), as src/boot.S reads it."""
    out = bytearray()
    seen = {}
    at = start = 0
    end = len(data)

    def extra(n):
        while n >= 255:
            out.append(255)
            n -= 255
        out.append(n)

    def sequence(literals, offset, length):
        match = 0 if offset is None else min(length - 4, 15)
        out.append(min(literals, 15) << 4 | match)
        if literals >= 15:
            extra(literals - 15)
        out.extend(data[start:start + literals])
        if offset is not None:
            out.extend(struct.pack("<H", offset))
            if length - 4 >= 15:
                extra(length - 4 - 15)

    while at + 4 <= end:
        key = data[at:at + 4]
        chain = seen.setdefault(key, [])
        best, where = 0, 0
        for candidate in reversed(chain[-24:]):
            if at - candidate > 65535:
                break
            n = 4
            while at + n < end and data[candidate + n] == data[at + n]:
                n += 1
            if n > best:
                best, where = n, candidate
        chain.append(at)
        if best >= 4:
            sequence(at - start, at - where, best)
            for p in range(at + 1, min(at + best, end - 3), 3 if best > 32 else 1):
                seen.setdefault(data[p:p + 4], []).append(p)
            at += best
            start = at
        else:
            at += 1
    sequence(end - start, None, 0)
    return bytes(out)


build.mkdir(exist_ok=True)
run("cargo", "run", "--quiet", "--release", "--manifest-path", here / "convert" / "Cargo.toml", "--", args.data, build, args.floor)

gcc = tool("gcc")
flags = ["-m68000", "-O2", "-ffreestanding", "-fno-ivopts", "-fno-delete-null-pointer-checks", "--param=min-pagesize=0", "-fomit-frame-pointer", "-fno-tree-loop-distribute-patterns", "-Wall", "-I", build]
if args.bench:
    flags.append("-DBENCH_AT_START")
objects = []
for name in ("start.S", "kernel.S", "math.S", "main.c"):
    obj = build / (name.replace(".", "_") + ".o")
    extra = ["-Wa,-I" + str(build)] if name.endswith(".S") else []
    run(gcc, *flags, *extra, "-c", here / "src" / name, "-o", obj)
    objects.append(obj)
elf = build / "game.elf"
run(gcc, "-m68000", "-nostdlib", "-Wl,-T," + str(here / "src" / "link.ld"), "-Wl,-e,start", "-Wl,--no-warn-rwx-segments", "-Wl,-Map," + str(build / "game.map"), "-o", elf, *objects)
run(tool("objcopy"), "-O", "binary", "-R", ".bss", elf, build / "game.bin")

program = (build / "game.bin").read_bytes()
chip = (build / "chip.bin").read_bytes()
first, second = lz4(program), lz4(chip)
packed = struct.pack(">I", len(first)) + first + b"\0" * (len(first) & 1) + struct.pack(">I", len(second)) + second
if 0x8000 + len(packed) + 5632 > 0x50000:
    sys.exit(f"{len(packed)} packed bytes are more than the loader has room for")
rounded = (len(packed) + 5631) // 5632 * 5632

run(gcc, "-m68000", "-c", "-Wa,--defsym,ROUNDED=%d" % rounded, here / "src" / "boot.S", "-o", build / "boot.o")
run(tool("ld"), "-Ttext=0", "-e", "block", "-o", build / "boot.elf", build / "boot.o", "--defsym", "ROUNDED=%d" % rounded)
run(tool("objcopy"), "-O", "binary", "-j", ".text", build / "boot.elf", build / "boot.bin")
block = bytearray((build / "boot.bin").read_bytes())
if len(block) > 1024:
    sys.exit("the boot block is too long")
block = block.ljust(1024, b"\0")
total = 0
for (word,) in struct.iter_unpack(">I", bytes(block)):
    total += word
    total = (total & 0xFFFFFFFF) + (total >> 32)
block[4:8] = struct.pack(">I", ~total & 0xFFFFFFFF)

disk = bytearray(block) + packed
disk = disk.ljust(901120, b"\0")
(build / "bevywolf-a500.adf").write_bytes(disk)
print(f"program {len(program)} bytes, chip data {len(chip)} bytes, {len(packed)} packed")
print("a500/build/bevywolf-a500.adf")

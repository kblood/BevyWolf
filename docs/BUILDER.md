# BevyWolf Builder

The [Rust launcher](../builder.rs) builds local copies for A500, A1200, A4000 and C64 from
the complete BevyWolf source tree. It runs the existing Python build scripts. The first
version has a text menu and needs the compilers listed in [the build guide](DEMO.md).
The game files stay on your machine. Cargo may need to download build dependencies.

## Run it

From the repository root, compile the launcher once.

    rustc --edition 2024 -O builder.rs -o bevywolf-builder.exe

On Linux, use `-o bevywolf-builder` and run `./bevywolf-builder`. On Windows, double-click
`bevywolf-builder.exe`. Keep the executable in the source tree. Set `PYTHON` to the path
of a Python 3.10+ interpreter if it has a different name on your system.

1. Enter the folder containing the [eight DOS files](DEMO.md#build-your-copy).
   Use the extension WL1 for shareware or WL6 for the registered game.
2. If both sets are complete, choose one. The menu checks names and nonzero sizes.
   Use files from the same release, since the names alone cannot prove compatibility.
3. Enter one or more systems separated by commas, or `all`.
4. Choose an output folder. Press Enter to use `dist/local` under the source tree.

For example, to build all three Amiga versions from a registered copy in PowerShell, run

    .\bevywolf-builder.exe "C:\Games\Wolf3D" WL6 a500,a1200,a4000 "D:\Retro"

For the first episode on C64, run

    .\bevywolf-builder.exe "C:\Games\Shareware" WL1 c64

Each target gets a fresh temporary source tree and just the eight selected files.
The [build script](../demo.py) leaves existing output folders alone. Choose another
destination to rebuild. A failed target is listed at the end so you can retry it separately.

| Target | Output | How to use it |
|---|---|---|
| A500 | `BevyWolf-a500-WL6` | Mount the drawer as a bootable hard drive. A stock 1 MB system needs most of its memory free. |
| A1200 | `BevyWolf-a1200-WL6` | Mount the drawer with an AGA profile and 2 MB Chip RAM. |
| A4000 | `BevyWolf-a4000-WL6` | Keep the program and assets together. Use a 68040 with FPU and a 256-colour mode. |
| C64 | `BevyWolf-c64-WL6` | Choose the Magic Desk or GMod2 cartridge. Attach the D64 to drive 8 for saves. |

Shareware outputs end in `-WL1`. The output contains converted game data. For GitHub,
keep the source kits separate from the locally built games.

## Release plan

The first release targets three separate Amiga builds. A500 and A1200 share rules and
conversion code, but their display routines, memory budgets and data files differ.
The A4000 runs the Rust simulation and loads the DOS archives with a local Paula cache.
Mixing their `data` directories would overwrite files of the same name with incompatible formats.

The goal is one Amiga installation with one entry point. A small 68000-compatible launcher
could select an engine using CPU, FPU, chipset and available memory, with a manual override.
It should release its memory before starting the game. Keep each engine's data in its own
drawer until the formats can be shared. A single executable for all three machines remains
an open engineering question.

For players without compilers, the next step is to separate the parts that depend on the
game data from those we can compile ahead of time. The Amiga converters currently generate
headers for the C compiler. The C64 converter generates assembler tables and cartridge
layouts. A graphical Bevy front end could use the same target and edition choices once
those build dependencies can be packaged or removed.

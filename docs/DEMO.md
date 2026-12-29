# BevyWolf shareware build kits

These are source previews for the first episode of the DOS shareware edition.
Each ZIP builds one system. The game data, Amiga OS files and ROMs are supplied
by the player. The code is licensed under GPL-3.0-or-later. See LICENSE and
docs/LICENSING.md for details.

## Build your copy

Extract the ZIP into a new directory. Install Python 3.10 or later and Rust
with Cargo and edition 2024 support. Use all eight files from the same
shareware installation.

    AUDIOHED.WL1  AUDIOT.WL1    GAMEMAPS.WL1  MAPHEAD.WL1
    VGADICT.WL1   VGAGRAPH.WL1  VGAHEAD.WL1   VSWAP.WL1

Run the command for your kit from the directory containing demo.py.

    python demo.py a500  --data "path/to/shareware"
    python demo.py a1200 --data "path/to/shareware"
    python demo.py a4000 --data "path/to/shareware"
    python demo.py c64   --data "path/to/shareware"

The result goes in dist/demo/BevyWolf-SYSTEM-WL1. Use --output to choose
a different parent directory. Existing game folders are never overwritten.

* **A500 and A1200** require m68k-amiga-elf-gcc. Set M68K_GCC_BIN to its bin
  directory if needed. Mount the output directory as a bootable hard drive in
  the matching PAL profile, or run bevywolf from that drawer in AmigaDOS.
* **A4000** requires the retro CLI, a host Bevy build environment and the
  [bevy-retro](https://github.com/kblood/bevy-retro) and
  [rust-amiga](https://github.com/kblood/rust-amiga) checkouts. Set BEVY_RETRO
  and RETRO_AMIGA to their absolute paths. See docs/AMIGA.md. Use a 68040
  with FPU and a 256-colour display. Run SetPatch and keep assets beside bevywolf.
* **C64** requires ca65 and ld65 from cc65. Set CC65_BIN to their directory
  if needed. Load bevywolf.crt as Magic Desk or bevywolf-gmod2.crt as GMod2.
  Mount bevywolf-save.d64 on drive 8 for saves. Keep your existing save disk
  when upgrading.

## Packaging

From the complete repository, run `python demo.py kits` to create the four
source ZIPs in dist/demo. Only these source ZIPs are intended for GitHub.
Locally built cartridges and Amiga drawers contain game data.
Local builds on 27 December 2026 used the complete DOS v1.4 WL1 set. The A500,
A1200 and C64 converters processed ten floors. For A4000 we paired the existing
executable with the WL1 files and prepared its audio cache separately. These
builds have not yet been play-tested. The individual source kits and the
multi-system launcher still need end-to-end checks on fresh installations.

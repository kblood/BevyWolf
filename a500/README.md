# BevyWolf on the Amiga 500: a trial

Floor 1 of your Wolfenstein 3D data on a stock PAL A500 (68000 at 7.09 MHz, OCS, 512 KB chip and 512 KB slow
memory), from one bootable floppy. It is not the Bevy game: a small program of its own, in C and 68000 assembly,
that reads the same data, in the manner of the [C64 version](../c64/README.md).

**It runs at about 15 pictures a second** (measured in Copperline; see below).

## Build

Needs Rust, Python, an `m68k-amiga-elf-gcc` (the one `cargo amiga setup` of rust-amiga installs) and your own
game files (`WL6`).

```
python a500/build.py --data <folder with the game files> [--floor N] [--gcc <folder of the compiler>]
copperline --factory --model A500 --video PAL a500/build/bevywolf-a500.adf
```

The disk and everything in `a500/build` holds converted game data. Keep it to yourself; none of it belongs in the
repository. Only floor 1 has been tried.

## Controls

| | Keyboard | Joystick (port 2) | Mouse (port 1) |
|---|---|---|---|
| Walk | Up/Down or W/S | up/down | forward/back |
| Turn | Left/Right | left/right | sideways |
| Step sideways | A/D, or Alt + Left/Right | | |
| Run | Shift | | |
| Shoot | Ctrl | fire | left button |
| Open or close a door | Space | second button | right button |

F1 shows pictures a second where the floor number is. F2 runs the measurement: 256 pictures from the start
position, turning, with nobody acting; the result appears as the score, in hundredths of a picture a second.

## What it does, and what it does not

There: textured walls (light and dark sides), sliding doors that close again, walking with collision, the pistol
with its animation, status bar with face, guards and dogs that stand, patrol, notice you, chase, attack, get hurt
and die, things to pick up, digitised sounds, death and starting over.

Missing: keys and locked doors, secret walls, the elevator and therefore finishing a floor, the other weapons,
enemies that open the way by sound, music, title, menus, saving, difficulty choice (it is fixed), other floors in
one disk, loading from a hard disk.

## How the picture is made

| Choice | Why |
|---|---|
| 320x200, 4 bitplanes (16 colours) | 32 colours is a fifth plane to write and less memory bandwidth for the processor. |
| View of 256x144 as 64x72 points of 4x2 dots | 4 608 points instead of 36 864. Two points across share a byte. |
| The copper shows every line twice | Half the rows to draw, at no cost to the processor. |
| Ceiling and floor are the background colour, set by the copper | Only walls and things are drawn. |
| The blitter clears the view while the processor casts rays | The two work at the same time. |
| Scalers generated at start, one per wall height (49 heights) | A wall column is straight `move.b` instructions: no stepping, no loop. |
| Textures of 32x32, converted to plane bytes for the left point, the right point and both | The scaler only moves bytes; OR combines two different columns. |
| The pistol is 4 attached hardware sprite pairs | It costs no drawing and has 15 colours of its own. |
| Three view buffers | No tearing, and no waiting for the vertical blank. |

Chunky-to-planar conversion was not considered for long: it costs a second pass over every point, and the A500 has
no time for it.

## Measurements

Copperline 1.5.0, `--model A500 --video PAL`, built-in AROS ROM.

- F2 run: 14.98 pictures a second.
- F1 while standing at single spots: 13 to 18, lowest in front of near walls that fill the view.
- Where the time goes (600 samples of the program counter during the F2 run): generated scalers 61 %, ray caster
  21 %, game logic and things 13 %, the rest 5 %.

Memory: program, tables and floor 1's textures take about 445 KB of the 512 KB of slow memory. Chip memory holds
the screens, the scalers and 161 KB of pictures, pistol and sounds.

## What is not verified

- No real A500, no Kickstart 1.2 or 1.3 and no other emulator has run the disk. The boot block uses only
  `AllocMem`, `trackdisk.device` and `Supervisor`, but that is untested on Commodore's ROM.
- Sound was checked only as far as the pistol shot being in the recorded audio at the right moment.
- The mouse, death and restart, and pick-ups have not been exercised by a test.
- Playing through the whole floor.

## A full version

- **Loading per floor.** One floor nearly fills memory. Each floor needs to load its own wall and enemy pictures,
  with an own disk loader or through AmigaDOS for hard disks.
- **Disks.** Floor 1 packs to 142 KB including shared pictures. With shared pictures stored once, one episode is
  likely two or three disks; all six want a hard disk. An estimate, not measured.
- **Memory for more enemy kinds.** Fewer animation frames or directions, or smaller pictures.
- **The rest of the game.** Keys, secret walls, elevator, weapons, bosses, menus, saving, music.
- **Speed.** The scalers are where to look first: skipping planes that a texture column does not use, or a
  narrower view as an option. The ray caster can be made faster too.

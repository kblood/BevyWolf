# BevyWolf on the Amiga 500

The game on a stock PAL A500 (68000 at 7.09 MHz, OCS, 512 KB chip and 512 KB slow memory) with a hard disk: all 60
floors of the full game, with music. It is not the Bevy game: a program of its own in C and 68000 assembly that reads
your Wolfenstein 3D data. It shares its rules and converter with the [Amiga 1200 version](../a1200/README.md) and has
its own way of drawing. Floors are read from disk one at a time.

**It runs at 17.6 pictures a second on floor 1 and mostly 14 to 19 elsewhere, with music** (measured in Copperline; see below).

| The title picture, 16 colours | The choice of episode |
|---|---|
| ![The title picture in 16 colours](../tools/site/shots/a500-title.png) | ![The choice of episode](../tools/site/shots/a500-menu.png) |

![An SS man in a grey stone room](../tools/site/shots/a500-game.png)

Screenshots from the Copperline emulator (an A500 with its built-in AROS ROM). The view of play was staged by writing the
player's place and ammunition into the emulated memory.

## Build

Needs Rust, Python, an `m68k-amiga-elf-gcc` (the one `cargo amiga setup` of rust-amiga installs) and your own
game files (`WL6`; only these have been tried).

```
python a500/build.py [--data <folder with the game files>] [--gcc <folder of the compiler>]
```

The result is `a500/build/volume`, 7.8 MB: the program `bevywolf`, `data/` and a startup-sequence. Everything in
`a500/build` holds converted game data. Keep it to yourself; none of it belongs in the repository.

### On an A500 with a hard disk

1. Copy `bevywolf` and the drawer `data` into one drawer, for example `DH0:BevyWolf`.
2. Start it from a Shell: `CD DH0:BevyWolf`, then `bevywolf`.

It needs about 810 KB free of the 1 MB, so start it before the Workbench is loaded, for example from a
startup-sequence. With more memory (fast or a larger expansion) it can be started from anywhere, and keeps more walls
ready. If there is too little it says so and leaves; the reason is also in `bevywolf-error.txt`. Quit gives the machine
back to the system.

### In Copperline

```toml
[machine]
profile = "A500"
[chipset]
video = "PAL"
[[filesys]]
path = "<...>/a500/build/volume"
volume = "BevyWolf"
bootpri = 6
```

### Why a drawer and not disks

The data is 7.7 MB, nine floppies' worth. The earlier trial took over the machine from a boot block; now AmigaDOS stays
alive, which costs 0.05 pictures a second and lets any hard disk the system knows be used.

The converter filters short instrument loops and AdLib effects before reducing their sample rate. Long effects use a lower sample rate to keep their full duration within the 8,000 or 16,000 byte limit.

## Controls

| | Keyboard | Joystick (port 2) | Mouse (port 1) |
|---|---|---|---|
| Walk | Up/Down or W/S | up/down | forward/back |
| Turn | Left/Right | left/right | sideways |
| Step sideways | A/D, or Alt + Left/Right | | |
| Run | Shift | | |
| Shoot | Ctrl | fire | left button |
| Open, use, push | Space | second button | right button |
| Weapons | 1 to 4 | | |
| Menu | Esc | | |

The mouse walks only while neither keys nor joystick move. F1 shows pictures a second where the floor number is. F2
measures: 256 pictures turning where the floor begins, the result in hundredths as the score.

## What it does

The six episodes: elevators, the secret floors, keys and locked doors, secret walls, all four weapons, the enemies and
bosses with their projectiles, lives, score and pick-ups, the status bar with face, menus with episode and difficulty,
floor statistics, digitised sounds and the music.

Missing, compared with the PC game: saving and loading, high scores, the death camera and the story screens between
episodes, the automap, and Spear of Destiny (untried). A gunshot wakes only the enemies that can see you. When you are
hit, only the border above the view turns red. In the game two of a song's voices are heard, because the other two of
Paula's channels play the sounds; in the menus all four are.

## Memory

Free under Copperline's AROS before the program starts: 899 KB of 1024 KB. (KB is 1000 bytes here.)

| What | Bytes | Where |
|---|---|---|
| The largest floor: walls, pictures, map, all in one file | 152 256 | any |
| Scalers, generated at start | 106 000 | any |
| Program, its variables and stack | about 85 000 | any |
| Tables, status bar art, font | 36 196 | any |
| The longest song | 21 264 | any |
| Sounds that stay, and those of one floor's enemies | 159 072 + 102 192 | chip |
| Instruments of one song (at most 86) | 45 752 | chip |
| Screens and copper lists | 48 000 | chip |
| The weapons as sprites | 32 800 | chip |
| Left to the system | about 53 000 | |

What a floor, its sounds and its song do not use of their room, and what is left over, holds wall columns made ready to
draw.

| Floor | File | Sounds of its enemies |
|---|---|---|
| 1 | 83 812 | 28 944 |
| 2 | 109 764 | 44 722 |
| 40 (episode 4, floor 10), the smallest | 42 632 | 22 296 |
| 58 (episode 6, floor 8), the largest | 152 256 | 58 204 |

## How the picture is made

| Choice | Why |
|---|---|
| 320x200, 4 bitplanes (16 colours, chosen for each floor) | 32 colours is a fifth plane to write and less memory bandwidth for the processor. |
| View of 256x144 as 64x72 points of 4x2 dots | 4 608 points instead of 36 864. Two points across share a byte. |
| The copper shows every line twice | Half the rows to draw, at no cost to the processor. |
| Ceiling and floor are the background colour, set by the copper | Only walls and things are drawn. |
| The blitter clears the view while the processor casts rays | The two work at the same time. |
| Scalers generated at start, one per wall height (49 heights) | A wall column is straight `move.b` instructions: no stepping, no loop. |
| Two different columns of the same height are put together first | One pass of writing instead of writing one and OR-ing the other in. |
| Walls of 32x32 kept at one byte a texel; a column is turned into plane bytes when first seen | Ready walls take twelve times the room. A picture uses at most 64 columns, and there is room for at least 267. |
| The weapon is 4 attached hardware sprite pairs | It costs no drawing and has 15 colours of its own. |
| Three view buffers | No tearing, and no waiting for the vertical blank. |

## Measurements

Copperline 1.5.0, `profile = "A500"`, PAL, its built-in AROS ROM, music on. The view turns on the spot where the floor
begins and enemies do not notice the player, so a fight costs more than these figures show.

| | Pictures a second |
|---|---|
| The old one-floor floppy, floor 1, no music | 14.98 |
| Floor 1 | 17.6 |
| Floor 2 | 16.0 |
| Median of all 60 floors | 16.75 |
| Fastest, episode 2 floor 9 | 20.8 |
| Slowest, episode 5 floor 4 | 9.6 |

Music costs 0.14 pictures a second. On floor 1 a picture takes about 56 ms: walls 33, casting 16, enemies' thinking 2,
things 3, the rest 2.

```
python a500/build.py --no-convert --args "bench 0 9"    # floors 1 to 10 into bench.txt in the drawer, then leaves
```

`floor N` starts on a floor (0 to 59) without title and menu, and `nomusic` leaves the music off.

## What has been tested

By script, in Copperline only:

- all 60 floors load, draw and leave in turn;
- floor 1 walked with keys from its start, through 12 doors, to the elevator, and on into floor 2 (with the enemies
  removed);
- shooting a guard, dying and starting over, a secret wall, a locked door without and with its key, a boss, the end of
  an episode, the menus and quitting to the Shell;
- keyboard and joystick both winning over the mouse;
- the pitch of a sample of the notes on every voice against the music data, with shots sounding at the same time.

## What is not verified

- **No real A500 and no Commodore ROM has run it.** It uses only system calls of Kickstart 1.2, but only AROS was at
  hand. How much memory a real machine with its hard disk controller leaves free is not known.
- Starting from a Workbench icon.
- Nobody has listened to the sound.
- No episode has been played from start to end; the secret elevator has not been taken.

The installed compiler (GCC 15.1.0) needs `-fno-ivopts`, which `build.py` passes.

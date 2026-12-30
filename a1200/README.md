# BevyWolf on the Amiga 1200

The game on a stock PAL A1200 (68EC020 at 14 MHz, 2 MB chip memory, no fast memory), in 256 colours. It is not the
Bevy game: a program of its own in C and 68000-family assembly that reads your Wolfenstein 3D data, grown from the
[Amiga 500 trial](../a500/README.md). Floors are read from disk one at a time.

**It runs at about 15 to 17 pictures a second on the stock machine** and about 22 with fast memory (measured in
Copperline; see below).

| The title picture, 256 colours | The choice of difficulty |
|---|---|
| ![The title picture in 256 colours](../tools/site/shots/a1200-title.png) | ![The choice of difficulty](../tools/site/shots/a1200-menu.png) |
| **Floor 1: a guard dog** | **Floor 2: guards and an SS man** |
| ![A guard dog leaping in a blue stone corridor](../tools/site/shots/a1200-dog.png) | ![Guards and an SS man in a wooden hall, the machine gun firing](../tools/site/shots/a1200-guards.png) |

Screenshots from the Copperline emulator (a stock A1200). The two views of play were staged by writing the player's place,
weapon and ammunition into the emulated memory.

## Build

Needs Rust, Python, an `m68k-amiga-elf-gcc` (the one `cargo amiga setup` of rust-amiga installs) and your own
game files (`WL6`; only these have been tried).

```
python a1200/build.py [--data <folder with the game files>] [--gcc <folder of the compiler>]
```

The result is `a1200/build/volume`: a bootable drawer of about 2.7 MB with the program `bevywolf`, `data/` and a
startup-sequence. On a real machine, copy `bevywolf` and `data/` into a drawer on the hard disk and start it from
the Shell or an icon of your own. In Copperline, mount the drawer as a boot volume:

```toml
rom = "<your Kickstart 3.1 A1200 ROM>"
[machine]
profile = "A1200"
[memory]
chip = "2M"
fast = "0"
[[filesys]]
path = "<...>/a1200/build/volume"
volume = "BevyWolf"
bootpri = 6
[chipset]
video = "PAL"
```

Everything in `a1200/build` holds converted game data. Keep it to yourself; none of it belongs in the repository.

The converter filters short instrument loops and AdLib effects before reducing their sample rate.

## Controls

| | Keyboard | Joystick (port 2) | Mouse (port 1) |
|---|---|---|---|
| Walk | Up/Down or W/S | up/down | forward/back |
| Turn | Left/Right | left/right | sideways |
| Step sideways | A/D, or Alt + Left/Right | | |
| Run | Shift | | |
| Shoot | Ctrl | fire | left button |
| Open, use, push | Space | second button (or fire with nobody ahead) | right button |
| Weapons | 1 to 4 | | |
| Menu | Esc | | |

F1 shows pictures a second where the floor number is. F2 runs the measurement in the game.

## What it does

The episodes in your data: 60 floors for the full game, with keys and locked doors, secret walls, elevators, the
secret floor, all four weapons, the enemies and bosses, their projectiles, lives, score and pick-ups, the status
bar with face, menus with episode and difficulty, floor statistics, digitised and chip sounds, and the music.

Missing, compared with the PC game: saving and loading, high scores, the death camera and the story screens between
episodes, the automap, and Spear of Destiny (untried). A gunshot wakes only the enemies that can see you, not those
that would hear it through open doors. There is no detail setting.

## How the picture is made

| Choice | Why |
|---|---|
| AGA, 320 pixels, 8 bitplanes, 64-bit fetch | The game's own 256 colours; the wide fetch leaves the bus to the processor. |
| View of 320x160 as 160x80 dots of 2x2 | Two and a half times the A500 version's columns. |
| The copper shows every line twice | Half the rows to draw. |
| Chunky buffer in chip memory, converted by the processor | Merging in two passes; rows of bare ceiling at the top are skipped. |
| Every other column is cast in full | A column between two that hit the same wall face only needs its distance worked out. |
| Unrolled column and post drawing | Textures of 64x64, read in steps of 16.16. |
| Three buffers, palette written by the copper | No tearing; flashes of damage and pick-ups change the palette only. |

## Measurements

Copperline 1.5.0, A1200 profile, PAL, Kickstart 3.1, no JIT. `bench floor N` draws 256 pictures turning on the spot
where the floor begins, with nobody acting, so a fight costs more than these figures show.

| Floor | Stock (2 MB chip) | With 8 MB fast |
|---|---|---|
| 1 | 17.4 | 22.2 |
| 2 | 16.5 | |
| 15 | 16.3 | |
| 31 | 14.9 (many things in view) | |
| 58 | 15.8 | |

On floor 1 a picture takes about 58 ms: walls 22, casting 15, conversion 15, things 5, logic 0.5.

```
python a1200/build.py --no-convert --args "bench floor 30"    # writes bench.txt into the drawer and leaves
```

## What is not verified

- No real A1200, no other emulator and no other Kickstart has run it.
- The sound has been checked only as being present in the emulator's recording; nobody has listened to it.
- The joystick and the mouse have not been exercised by a test.
- Only a few floors and fights have been played by script; no episode has been played from start to end. All 60
  floors have been checked to fit the program's limits.

The installed compiler (GCC 15.1.0) needs `-fno-ivopts`; see the [A500 notes](../a500/README.md).

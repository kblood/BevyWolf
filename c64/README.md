# BevyWolf on the Commodore 64: a trial

Walls and doors of floor 1 on a stock 1 MHz PAL C64, joystick in port 2. No enemies, weapons, status bar or sound.
It is not the Bevy game: a separate program in 6502 assembly that reads the same data.

## Build

Needs Rust, Python, [cc65](https://cc65.github.io/) (`ca65`, `ld65`) and your own game files (`WL6` or `WL1`).

```
python c64/build.py --data <folder with the game files> --ca65 <folder of cc65>/bin
x64sc -pal -autostartprgmode 1 -joydev2 1 c64/build/bevywolf.prg
```

Stick forwards and back walks, left and right turns, fire opens the door ahead. `-joydev2 1` is the number pad.

**`c64/build/` holds converted game data. Do not commit or pass on anything from it.**

## How it works

- The bitmap never changes: in every cell the upper four lines are set, the lower four clear. One byte of screen
  memory colours two blocks of 8 by 4 dots, so the 40 by 40 block view (160 lines) is 800 bytes.
- Two screen memories take turns; `$D018` is switched in the vertical blank.
- 40 rays, one per column, in 8.8 fixed point over a 1024 step circle. Multiplications are quarter squares.
- One unrolled painter per wall height (32 heights) writes the column with ceiling and floor. Nothing is cleared.
  A column that is already right in that screen memory is left alone.
- Textures are 16 by 16 in the C64's colours, 16 of them.

Casting at one ray per character and painting each height with its own routine are ideas from Kweepa's
[Wolf64](https://github.com/Kweepa/Wolf64). No code or data of it is used: its repository states no licence.

## Speed

PAL, emulated cycles in VICE 3.8, including what the video chip takes:

| | cycles per picture | pictures a second | casting | painting |
|---|---:|---:|---:|---:|
| turning, every column painted | 65 000 – 68 000 | 14.5 – 15.1 | 52 000 – 56 000 | 11 600 – 12 300 |
| standing still | 58 500 | 16.8 | 55 700 | 2 000 |

Casting is four fifths of the work. A new picture appears only at a vertical blank.

## Memory

| Address | What | Bytes |
|---|---|---:|
| `$0340`, `$0600-$07FF` | state the checks read, column and door tables | |
| `$0801-$1E7F` | code and tables | 5.6 K |
| `$1E80-$3FFF` | free | 8.4 K |
| `$4000-$47FF` | two screen memories | 2 K |
| `$4800-$57FF` | map, 64 by 64 | 4 K |
| `$5800-$5FFF` | distance to wall height | 2 K |
| `$6000-$7FFF` | bitmap | 8 K |
| `$8000-$9FFF` | textures | 8 K |
| `$A000-$C537` | painters | 9.3 K |
| `$C538-$CFFF`, `$E000-$FFF9` | free | 10.7 K |

`build/main.map` has the exact sizes. The `.prg` is 48 KB with the gaps and the screens in it.

## Check

```
python c64/test/check.py --vice <x64sc>
```

Runs VICE in warp mode through its monitor: 61 places compared with a floating point caster (at the last run 2 of
2440 columns more than one height step off, 17 with another texture, 6 more than one texture column off), the video
output against screen memory, turning and walking, a door from shut to open, through and shut again, a half open
door, and the timing above. Pictures land in `c64/build/check/`.

The joystick is tested by pulling the lines of port 2 low from the machine's side; a real stick on a real C64 has not
been tried, nor has the program run on real hardware.

## Missing, and limits

- Floor 1 has 31 wall pages (light and dark sides, doors); 16 are kept, the rest borrow the most similar one.
- Sixteen texels across and coarse 8 by 4 blocks: fine detail such as pictures on walls is hard to read.
- Locks are ignored, pushwalls are plain walls, things on the floor do not exist and do not block.
- Only floor 1. Loading 48 KB from a real 1541 without a fast loader is slow.

Next, roughly in order: faster casting; a weapon and status bar (the lower 40 lines are free); enemies as sprites;
a cartridge with more textures and floors (Bevy Retro's `c64/cart`); sound (`c64/sound` there).

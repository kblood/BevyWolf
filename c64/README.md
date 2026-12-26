# BevyWolf on the Commodore 64: a trial

Floor 1 on a stock 1 MHz PAL C64: walls, doors, secret walls, status bar, pistol, things to pick up, guards and
dogs. No sound. It is not the Bevy game: a separate program in 6502 assembly that reads the same data.

## Build

Needs Rust, Python, [cc65](https://cc65.github.io/) (`ca65`, `ld65`) and your own game files (`WL6` or `WL1`).

```
python c64/build.py --data <folder with the game files> --ca65 <folder of cc65>/bin
x64sc -pal -autostartprgmode 1 -joydev2 1 -controlport1device 3 -mouse -reu -reusize 512 c64/build/bevywolf.prg
```

Leave out `-reu -reusize 512` for a stock C64: it is the same program.

**`c64/build/` holds converted game data. Do not commit or pass on anything from it.**

## Controls

| | joystick, port 2 | 1351 mouse, port 1 |
|---|---|---|
| turn | left, right | sideways |
| walk | forwards, back | forwards, back |
| shoot | fire | left button |
| open a door or a secret wall | fire with nobody in the sights, or the space bar | right button |

Fire shoots; with nobody in the sights and a door or secret wall within reach it opens that instead. `-joydev2 1`
makes VICE's number pad the joystick.

## What is in it

Rules and numbers follow `crates/wolf-core`, in whole numbers. Difficulty is the middle one.

- Doors open, stay open a while and wait for whoever stands in them. Secret walls slide two cells.
- Status bar with floor, score, lives, face, health and ammo. Pistol as hardware sprites; a machine gun can be found.
- Food, first aid, clips, treasure, the extra life; blocking furniture blocks.
- 20 guards and dogs: standing and patrolling, noticing, a delay, chasing, shooting and biting, pain, dying, a
  dropped clip. All eight views. When the player dies the floor starts again with a life less.

## With a RAM expansion (REU)

The program looks for a REU of 512 K at start (384 K are used) and fills it itself, which takes about 4 s more
(6.3 s against 2.1 s to the first picture, loading aside). It then:

- uses all 31 wall pages of floor 1: each of 64 regions of the map has its own 16 textures, copied in when the
  player crosses into it (about 9,000 cycles). Of the wall faces that can be seen, 99.3% then show their own page,
  against 89.0% with the one set.
- fetches each sprite column ready unpacked, which saves about 300 cycles a column.
- fetches each ray's eight numbers, which saves about 90 cycles a ray (casting is 7% faster).

Painting itself gains nothing: it writes every 40th byte, which the REU cannot do. Sprites with more texels than
now were left out: from one tile away the screen is coarser than the 24 there are.

## How it works

- The bitmap never changes: in every cell the upper four lines are set, the lower four clear. One byte of screen
  memory colours two blocks of 8 by 4 dots, so the 40 by 40 block view (160 lines) is 800 bytes.
- Two screen memories take turns; `$D018` is switched in the vertical blank.
- 40 columns in 8.8 fixed point over a 1024 step circle. Every second ray is cast, and those between only where
  the neighbours met different faces. Multiplications are quarter squares.
- One unrolled painter per wall height (32 heights) writes the column with ceiling and floor.
- Things and actors are 4 bit pictures, 24 texels to the tile, scaled in software and clipped against a distance
  per column.
- The code is in `asm/`: `main.s` (start and main loop), `cast.s`, `paint.s`, `math.s`; the game in `player.s`,
  `world.s`, `doors.s`, `push.s`, `actors.s`, `gun.s`, `life.s`; drawing in `things.s` and `hud.s`; `input.s`,
  `reu.s` and `boot.s`. The converter is `convert/`.

Casting at one ray per character and painting each height with its own routine are ideas from Kweepa's
[Wolf64](https://github.com/Kweepa/Wolf64). No code or data of it is used: its repository states no licence.

## Speed

Pictures a second, PAL, emulated cycles in VICE 3.8 including what the video chip takes. The places are walls
only, three picked at random and the start; guards walk about, so figures with them vary from run to run.

| | stock | REU |
|---|---:|---:|
| turning at the start, every column painted | 12.0 | 12.6 |
| standing at the start | 10.6 | 11.4 |
| three other places, turning | 8.2 to 9.3 | 8.8 to 11.5 |
| open corridor, nobody there | 6.9 | 7.7 |
| the same with four guards in view, standing | 5.5 | 6.2 |
| the same while they walk up | 4.8 | 5.2 |

With no actors on the floor at all: 14.5 and 15.4 turning at the start, 9.8 to 11.1 and 10.6 to 11.9 elsewhere.
A new picture appears only at a vertical blank.

## Memory

| Address | What |
|---|---|
| `$0340`, `$0600-$07FF` | state the checks read, column and door tables |
| `$0400-$0511` | REU code |
| `$0801-$3F21` | code and tables |
| `$4000-$47FF` | two screen memories |
| `$4800-$5F1B` | sprites, pictures, status bar data |
| `$6000-$7F3F` | bitmap |
| `$8000-$9FFF` | wall textures (at start `$8000-$8E1B` holds what fills the REU) |
| `$A000-$C537` | painters |
| `$C600-$CAF4` | variables |
| `$CB00-$CF4A` | the rest of the code |
| `$D000-$DFFD`, `$F500-$FAE4` | pictures (RAM under the chips and the KERNAL) |
| `$E000-$EFFF` | map |
| `$F000-$F4D0` | height table, picture drawing |

Free, in pieces: about 220 bytes below `$4000`, 240 from `$0511`, 230 from `$5F1C`, 180 from `$CF4B` and 1.3 K from
`$FAE5`. `build/main.map` has the exact sizes. The `.prg` is 50 KB.

In the REU: bank 0 the rays' numbers and each set's wall tables, banks 1 and 2 the unpacked pictures, banks 3 and 4
the 16 texture sets.

## Check

```
python c64/test/check.py --vice <x64sc>
python c64/test/check.py --vice <x64sc> --reu
```

Runs VICE in warp mode through its monitor and checks: 61 places against a floating point caster (at the last run
96.5% of blocks alike), video output, joystick, walls, doors, status bar, pistol, space bar, mouse, things and
actors drawn against the reference, every kind of pickup, blocking furniture, what guards and dogs do, dying and
starting over, secret walls, and the timing; with `--reu` also the textures of every region. Pictures land in `c64/build/check/`.

The joystick is tested by pulling the lines of port 2 low from the machine's side, and the mouse by handing the
program made-up counter readings (with VICE's own mouse options only that nothing moves by itself was checked). A
real stick or mouse on a real C64 has not been tried, nor has the program run on real hardware.

## Missing, and limits

- Only floor 1. No locks, no other floors, no saving.
- Without a REU, 16 of floor 1's 31 wall pages (light and dark sides, doors) are kept; the rest borrow the most
  similar one. With one, a far wall can change its look as the player crosses into another region.
- Coarse 8 by 4 blocks: a guard five tiles off is a handful of blocks, and fine detail on walls is hard to read.
- Guards turn at the middle of a tile and only the four straight ways on their rounds; a dropped clip lies at the
  middle of its tile. Gunfire alerts nobody, as in `wolf-core`.
- No sound yet: there is little memory left, and Bevy Retro has no 6502 sound player to take.
- Loading 50 KB from a real 1541 without a fast loader is slow.

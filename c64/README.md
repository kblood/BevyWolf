# BevyWolf on the Commodore 64: a trial

All the floors of your Wolfenstein 3D data on a stock 1 MHz PAL C64, as one cartridge: walls, doors, keys, secret
walls, the elevator, status bar, pistol, machine gun and chain gun, things to pick up, enemies and bosses. No sound.
It is not the Bevy game: a separate program in 6502 assembly that reads the same data.

## Build

Needs Rust, Python, [cc65](https://cc65.github.io/) (`ca65`, `ld65`) and your own game files (`WL6`).

```
python c64/build.py --data <folder with the game files> --ca65 <folder of cc65>/bin
x64sc -pal -joydev2 1 -controlport1device 3 -mouse -reu -reusize 512 -cartcrt c64/build/bevywolf.crt
```

Leave out `-reu -reusize 512` for a stock C64: it is the same cartridge.

The build writes `bevywolf.crt` (Magic Desk) and `bevywolf-gmod2.crt` (GMod2): the same 512 KB behind two headers.

**`c64/build/` holds converted game data. Do not commit or pass on anything from it, the `.crt` files included.**

## Controls

| | joystick, port 2 | 1351 mouse, port 1 |
|---|---|---|
| turn | left, right | sideways |
| walk | forwards, back | forwards, back |
| shoot | fire | left button |
| open a door or a secret wall, throw the elevator's switch | fire with nobody in the sights, or the space bar | right button |

`-joydev2 1` makes VICE's number pad the joystick.

## What is in it

Rules and numbers follow `crates/wolf-core`, in whole numbers. Difficulty is the middle one.

- Every floor of the data (60 for `WL6`). The elevator's switch leads on, the secret elevator to the secret floor,
  and score, lives, health, ammunition and weapons go along. Keys stay on their floor.
- Doors, locked doors and the two keys, secret walls.
- Pistol, machine gun, chain gun. Food, first aid, clips, treasure, the extra life; blocking furniture blocks.
- Guards, dogs, SS, officers, mutants and the bosses: standing and patrolling, noticing, a delay, chasing, shooting
  and biting, pain, dying, what they drop, all eight views. A boss with a second shape changes into it, and a boss
  whose death ends the episode does.
- When the player dies the floor starts again with a life less; with none left, a new game.

## The cartridge

Magic Desk: 8 KB at `$8000`, the bank number in `$DE00`. Not EasyFlash, which has RAM at `$DF00`, where the REU is
controlled.

| Bank | What |
|---|---|
| 0 | start-up |
| 1 | the floor loader, copied into the bitmap while a floor loads |
| 2 to 7 | the program, copied to RAM at start |
| 8 on | data: the floors, their things, wall pages, pictures, status bar |

Code runs from RAM; things and pictures are read from the banks while drawing.

### Size

Measured over the 60 floors of `WL6`:

| | bytes |
|---|---:|
| floors (map, tables, actors, things) | 345,695 |
| 268 pictures of things and actors | 32,939 |
| 106 wall pages | 13,568 |
| all data | 405,057 |
| with the program's banks | 470,593 of 524,288 |

So it all fits 512 KB, with about 53 KB to spare. Sound would not all fit beside it as it is in the game files:
PC speaker effects are 10 KB and AdLib effects 13 KB, but the music is 297 KB and the digitised sounds 392 KB.
Music and effects rewritten for the SID would be far smaller; with the originals' samples it takes a 1 MB Magic Desk
(the writer and the bank number allow it; the GMod2 file would not be written).

### What the formats allow

Read in each project's source or documentation; only VICE at 512 KB was run.

| | Magic Desk (type 19) | GMod2 (type 60) |
|---|---|---|
| VICE 3.8 | up to 1 MB | 512 KB and a 2 KB EEPROM |
| MiSTer C64 core | up to 1 MB | 512 KB; no EEPROM seen in the source |
| Ultimate 64, II+ | up to 1 MB | 512 KB and EEPROM, on U64 and II+ |

VICE 3.8 starts both 512 KB files, with and without a REU. No MiSTer, Ultimate or real C64 has run them.

### Saving

Not built. A game saved is little (floor, player, what is open and taken and dead), and it need not go on the
cartridge:

- **To disk** (a D64 in drive 8) while the game runs from the cartridge: works with either format. It needs the
  KERNAL, or an own serial routine in a bank, with the interrupts, the mouse and the sprites quiet meanwhile.
- **To the GMod2's EEPROM** (2 KB, through `$DE00`, so the REU is not disturbed): no drive, but only on GMod2.
- A plain Magic Desk cannot write itself.

## With a RAM expansion (REU)

The program looks for a REU of 512 K at start and fills it itself, for each floor, which keeps the screen dark for
about 6 to 8 s instead of 1.5 s. After a death the floor is still there. It then:

- uses all the floor's wall pages (64 at most): each of 64 regions of the map has its own 16 textures, copied in
  when the player crosses into it (about 9,000 cycles). On floor 1, 99.3% of the wall faces that can be seen then
  show their own page, against 89.0% with the one set.
- fetches each sprite column ready unpacked and each ray's eight numbers.

Bank 0 holds the rays' numbers and each set's wall tables, banks 1 to 4 the unpacked pictures, banks 5 to 7 the
texture sets.

## How it works

- The bitmap never changes: in every cell the upper four lines are set, the lower four clear. One byte of screen
  memory colours two blocks of 8 by 4 dots, so the 40 by 40 block view (160 lines) is 800 bytes.
- Two screen memories take turns. `$D018` is switched as soon as a picture is finished if the beam is below the view,
  and by a raster interrupt at the foot of the view if not.
- 40 columns in 8.8 fixed point over a 1024 step circle. Every second ray is cast, and those between only where
  the neighbours met different faces. Multiplications are quarter squares, from tables built at start; a ray's
  factors stay patched into the code until they change. Open floor has a loop of its own.
- Nothing is cast while the player, the doors and a moving secret wall are as in the last picture, and the list of
  things to draw is kept while nothing that goes into it has changed. Actors are still moved and drawn every picture.
- One unrolled painter per wall height (32 heights) writes the column with ceiling and floor.
- Things and actors are 4 bit pictures, 24 texels to the tile, scaled in software and clipped against a distance
  per column.
- The code is in `asm/`: `main.s` (start and main loop), `cast.s`, `paint.s`, `math.s`; the game in `player.s`,
  `world.s`, `doors.s`, `push.s`, `actors.s`, `gun.s`, `life.s`; floors in `level.s` and `loader.s`; drawing in
  `things.s` and `hud.s`; `input.s`, `reu.s`, `boot.s`, `cart.s`. The converter is `convert/`.

Casting at one ray per character and painting each height with its own routine are ideas from Kweepa's
[Wolf64](https://github.com/Kweepa/Wolf64). No code or data of it is used: its repository states no licence.

## Speed

Pictures a second on floor 1, PAL, emulated cycles in VICE 3.8 including what the video chip takes. "Before" is the
floor 1 `.prg` this replaces, measured the same way, from a fresh start with the player kept alive.

| | before | cartridge | before, REU | cartridge, REU |
|---|---:|---:|---:|---:|
| turning at the start, every column painted | 12.9 | 13.4 | 13.4 | 14.0 |
| three other places, turning | 9.3 to 10.1 | 9.6 to 10.5 | 9.8 to 10.7 | 10.1 to 11.2 |
| turning, unchanged columns skipped | 12.0 | 12.6 | 12.5 | 13.0 |
| standing at the start | 24.2 | 25.7 | 25.1 | 26.9 |

With nobody about, the two are within 2% of each other. `check.py` prints its own figures, which vary more, as the
actors are then wherever its earlier tests left them.

## Memory

| Address | What |
|---|---|
| `$0002-$00A6` | zero page |
| `$0200`, `$0400-$0511` | bank copying, REU code |
| `$0801-$378D` | code and tables |
| `$3800-$3FFF` | quarter squares |
| `$4000-$4FFF` | two screen memories, sprites |
| `$5000-$5DF1`, `$5F20` | the floor's tables |
| `$6000-$7F3F` | bitmap (the loader's place while loading) |
| `$8000-$9FFF` | wall textures |
| `$A000-$C537` | painters |
| `$C600-$C9AE` | variables |
| `$CB00-$CFEB`, `$F000-$F4D2`, `$FB00-$FCAB` | the rest of the code |
| `$D000-$D5FF` | the things near the player |
| `$E000-$EFFF` | map |
| `$F500-$FAFF` | actors |

About 4 KB are free, in pieces, the largest from `$D600`. `build/main.map` has the exact sizes.

## Check

```
python c64/test/check.py --vice <x64sc>
python c64/test/check.py --vice <x64sc> --reu
python c64/test/check.py --vice <x64sc> --all-floors
python c64/test/check.py --vice <x64sc> --gmod2
```

Runs VICE in warp mode through its monitor, starting from the `.crt`, and checks: places against a floating point
caster, video output, joystick, walls, doors, status bar, pistol, space bar, mouse, things and actors drawn against
the reference, every kind of pickup, blocking furniture, what guards and dogs do, dying and starting over, secret
walls, a locked door and its key, the chain gun, the elevator from floor 1 to 2 and to the secret floor, a late
floor, a boss's two shapes and the end of an episode, and the timing. `--all-floors` also loads each floor and looks
at its map, actors and walls; `--reu` also checks the textures of every region. Pictures land in `c64/build/check/`.

The joystick is tested by pulling the lines of port 2 low from the machine's side, and the mouse by handing the
program made-up counter readings (with VICE's own mouse options only that nothing moves by itself was checked). A
real stick or mouse on a real C64 has not been tried, nor has the program run on real hardware.

## Missing, and limits

Against `wolf-core` and the game:

- No sound or music, no menu, title, floor statistics or high scores, no saving.
- No knife, and no choosing a weapon: the best one found is used.
- What some bosses throw (needles, rockets, fireballs) hits at once instead of flying, and those who back away
  from a close player in `wolf-core` do not.
- The ghosts of the hidden floor of episode 3 are absent; `wolf-core`'s built-in definition has none either.
- A boss floor's end goes straight to the next episode's first floor.
- Enemies far from the player walk their rounds in a simpler way. Locked doors are not opened by them.
- Guards turn at the middle of a tile and only the four straight ways on their rounds; what they drop lies at the
  middle of its tile. Gunfire alerts nobody, as in `wolf-core`.
- The chain gun's picture is cut to the pistol's and machine gun's size.
- Without a REU, 16 of a floor's wall pages are kept; the rest borrow the most similar one. With one, a far wall
  can change its look as the player crosses into another region. A floor with more than 64 pages shows some walls
  with another page either way.
- Coarse 8 by 4 blocks: a guard five tiles off is a handful of blocks, and fine detail on walls is hard to read.
- The screen is dark while a floor loads.
- Only `WL6` has been built and checked, not `WL1` or the mission packs.

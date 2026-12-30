# BevyWolf on the Commodore 64: a trial

All the floors of your Wolfenstein 3D data on a stock 1 MHz PAL C64, as one 512 KB cartridge: title and menus,
walls, doors, keys, secret walls, the elevator, status bar, knife, pistol, machine gun and chain gun, things to pick
up, enemies and bosses, sound effects and music on the SID, saved games and high scores on disk.
It is not the Bevy game: a separate program in 6502 assembly that reads the same data.

| Floor 2: an SS man and the machine gun | Floor 1: a guard aiming |
|---|---|
| ![An SS man and the machine gun on floor 2](../tools/site/shots/c64-ss.png) | ![A guard aiming, in front of blue stone](../tools/site/shots/c64-guard.png) |
| **The main menu** | **The choice of episode** |
| ![The main menu](../tools/site/shots/c64-menu.png) | ![The choice of episode](../tools/site/shots/c64-episodes.png) |

Screenshots from the VICE emulator, without a RAM expansion, in the chip's ordinary sixteen colours. The two views of play
were staged through VICE's monitor (place, enemy, weapon and the numbers in the status bar), not recorded from play.

## Build

Needs Rust, Python, [cc65](https://cc65.github.io/) (`ca65`, `ld65`) and your own game files (`WL6`).

```
python c64/build.py --data <folder with the game files> --ca65 <folder of cc65>/bin
x64sc -pal -joydev2 1 -controlport1device 3 -mouse -reu -reusize 512 -8 c64/build/bevywolf-save.d64 -cartcrt c64/build/bevywolf.crt
```

Leave out `-reu -reusize 512` for a stock C64: it is the same cartridge. The disk in drive 8 is for saved games and
high scores; without it the game plays, and says the disk failed when asked to load or save.

The build writes `bevywolf.crt` (Magic Desk) and `bevywolf-gmod2.crt` (GMod2), both 512 KB with the same content,
and, if it is not there yet, an empty formatted `bevywolf-save.d64`. An existing disk is never written over by the
build.

**`c64/build/` holds converted game data. Do not commit or pass on anything from it, the `.crt` files included.**

`--ca65` may be left out when cc65 is on the PATH or `CC65_BIN` names its folder. Without `--data` the game files are
taken from `amiga/assets`. `--build-dir <folder>` puts the output somewhere else; `check.py` only reads `c64/build`.

### Own colours on a C64 Ultimate

`--own-colours` makes the program set the sixteen colours itself on a C64 Ultimate with firmware 1.2.0 or later and
the Command Interface enabled (`asm/front.s`). Anywhere else nothing changes.

- **The title** is a second picture with sixteen colours fitted to it (`convert/src/own.rs`).
- **The menus and the game** keep their pictures. Each colour number only gets the average of the PC's colours in the
  dots of the walls, floor, ceiling, things, weapons and status bar that are shown with it (`convert/src/gamepal.rs`),
  so that the greys, the blue of the stone, the brown of the wood and BJ's skin are the game's own. The menus use the
  same sixteen. Black and white stay as they are.

It costs about 8 KB of the cartridge, nearly all of it the second title, which leaves 4 KB. The colours are one set
for the whole screen: setting them takes too long to give the view and the status bar a set each. The Ultimate's own
menu takes the program's colours while it is open. After a reset the colours may stay until the program starts again,
which puts the firmware's back first; this has not been tried. VICE has no Command Interface, so it shows none of it,
and **the colours in the menus and the game have not been run on a real C64 Ultimate yet**.

### A title picture from a file

`--title <png>` uses a picture of your own as the title: a colour PNG, 320 by 200, with no more than two colours in
an 8x8 cell and sixteen in all. An ordinary C64 gets chip colours near them, chosen so that areas which meet stay
apart. With `--own-colours` a C64 Ultimate shows the picture's own on the title, if black is one of the sixteen or
there are no more than fifteen. How such a picture is made: [the C64 title picture](../docs/C64-TITLE.md).

## Controls

| | joystick, port 2 | 1351 mouse, port 1 | keyboard |
|---|---|---|---|
| turn | left, right | sideways | A, D or cursor left, right |
| walk | forwards, back | forwards, back | W, S or cursor up, down |
| run | | | either Shift with W or S |
| shoot | fire | left button | |
| open a door or a secret wall, throw the elevator's switch | fire with nobody in the sights | right button | space |
| knife, pistol, machine gun, chain gun | | | 1 to 4 |
| menu | fire held for 3 s, stick centred, nobody in the sights | both buttons | Run/Stop |
| in the menus | up, down, fire | | cursor keys, Return or space |

Keyboard, joystick and mouse all count at the same time: a key does what the same push of the stick would, the two
together go no faster than one, and the mouse adds its own way. Left and right together cancel out; forwards and back
together go back. While the stick is pushed, the keys that share its line are not seen, as the C64 cannot tell them
apart: pulled back it hides W, A, S and the left Shift, to the left D, forwards the cursor keys.

On a C64 the cursor keys go up and left with Shift, which VICE presses by itself for the PC's arrow keys. So Shift does not
run with them, and up and right together cannot be told from up and left. W A S D have neither limit.

`-joydev2 1` makes VICE's number pad the joystick. The menus are driven by the joystick and the keyboard; the mouse
moves the cursor in them too.

## What is in it

Rules and numbers follow `crates/wolf-core`, in whole numbers.

- **Front end:** title, main menu (new game, sound, control, load, save, scores, end game, back), episode and the four
  difficulties, sound options (effects and music each on or off), a page of controls, the statistics after a floor
  with their bonuses, a screen for the secret floor, death and game over, the end of an episode, seven high scores
  with names. The pictures and letters are the game's own, cut down to what the C64 can show.
- **Difficulty:** which actors are there and how much health they have; at the easiest the player takes a quarter of
  the harm.
- Every floor of the data (60 for `WL6`). The elevator's switch leads on, the secret elevator to the secret floor,
  and score, lives, health, ammunition and weapons go along. Keys stay on their floor.
- Doors, locked doors and the two keys, secret walls.
- Knife, pistol, machine gun, chain gun. Without rounds the knife comes out, and with new ones the gun comes back.
  Food, first aid, clips, treasure, the extra life; blocking furniture blocks.
- Guards, dogs, SS, officers, mutants and the bosses: standing and patrolling, noticing, a delay, chasing, shooting
  and biting, pain, dying, what they drop, all eight views. A boss with a second shape changes into it, and a boss
  whose death ends the episode does. What bosses throw (needles, fireballs, rockets) flies and can be stepped out of;
  those who throw needles and rockets back away from a player within four tiles.
- The four ghosts of floor 10 of episode 3: they come, hurt whom they touch and cannot be shot.
- Those who are after the player, and those on their rounds, open the unlocked doors in their way.
- When the player dies the floor starts again with a life less; with none left, the scores and the title.
- The face in the status bar is animated as in the original: seven stages by health and the dead one, and in each
  stage a glance to one side or the other now and then. How the face, the status bar and the menus' pictures got to
  look as they do, round by round: [The face and the status bar](../docs/C64-HUD.md).

![The face from full health to dead](../tools/site/shots/c64-face-health.png)

The face at seven stages of health and dead, cut from VICE's screen and enlarged. Below it, all 22 faces: ahead and the two
glances for each stage, and the dead one.

![All 22 faces](../tools/site/shots/c64-face-all.png)

## The cartridge

Magic Desk: 8 KB at `$8000`, the bank number in `$DE00`. Not EasyFlash, which has RAM at `$DF00`, where the REU is
controlled.

| Bank | What |
|---|---|
| 0 | start-up |
| 1 | the floor loader, copied into the bitmap while a floor loads |
| 2 to 5 | the program, copied to RAM at start; behind it, at `$8A00` of bank 5, the sprites over the faces |
| 6 | the sound player, copied to `$4D00` and `$C538` |
| 7 | the menus and the disk routines, copied to `$A000` while they are up |
| 8 on | data: the floors, their things, wall pages, pictures, status bar |

Code runs from RAM; things and pictures are read from the banks while drawing.

### Size

Measured over the 60 floors of `WL6`:

| | bytes |
|---|---:|
| floors (map, tables, actors, things), packed | 278,254 |
| 281 pictures of things and actors | 35,067 |
| 106 wall pages | 13,568 |
| sound effects | 7,695 |
| 27 tracks of music | 59,535 |
| all data, the menus' screens included | 446,403 |
| with the program's banks, of 524,288 | 511,939 |

About 12 KB are left. The formats, as their projects' sources or documentation have them (only VICE was run):

| | Magic Desk (type 19) | GMod2 (type 60) |
|---|---|---|
| VICE 3.8 | up to 1 MB | 512 KB and a 2 KB EEPROM |
| MiSTer C64 core | up to 1 MB | 512 KB; no EEPROM seen in the source |
| Ultimate 64, II+ | up to 1 MB | 512 KB and EEPROM, on U64 and II+ |

VICE 3.8 starts both files, with and without a REU. No MiSTer, Ultimate or real C64 has been tried by the build.

## Saving

To the disk in drive 8, through the KERNAL (`asm/disk.s`), with the game standing still and the screen's interrupt
off meanwhile. Three slots, `SAVE0` to `SAVE2`, each the floor, the difficulty, the player, the doors and secret
walls, what is taken, the actors and the map, packed; and `SCORES`, read at start and written after a name is
entered. The disk must be formatted; a new D64 from the build is. What has been thrown and is in the air is saved
with the rest.

The GMod2's EEPROM is not used: it would help only one of the two cartridges.

## Sound

The converter (`convert/src/sound.rs`) makes both from the game's own files; the player is `asm/sound.s`, run once
a frame from the raster interrupt.

- **Effects:** each AdLib effect is rendered as the PC game would sound it (`wolf-core`'s OPL2) and fitted to one
  SID voice, frame by frame. The fitting code in `convert/src/chip/` is from Bevy Retro, by the same author.
- **Music:** from the register writes of each AdLib (IMF) track, three notes are chosen for every frame: the bass,
  the top line, and a drum or a third line. Instruments become SID waves and envelopes. No filter or ring modulation.
- **Together:** an effect takes the third voice while it lasts; the track goes on underneath.
  When the effect ends, a pitched note with at least three ticks left resumes. Drum hits stay silent until the next attack.
- The digitised sounds (guard shouts and the like as recordings) are not used: playing samples would take much of
  the processor. Their AdLib versions play instead.
- The cost is 1 to 2% of the picture rate while turning (measured with the world frozen, sound off against on).

`check.py --record` writes `build/check/sound.wav`, 28 seconds of floor 1 with a few shots, from the emulated SID.

## With a RAM expansion (REU)

The program looks for a REU of 512 K at start and fills it itself, for each floor, which keeps the screen dark
several seconds longer than without one. After a death the floor is still there. It then:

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
  `things.s` and `hud.s`; menus in `front.s` and `disk.s`; `sound.s`, `input.s`, `reu.s`, `boot.s`, `cart.s`. The
  converter is `convert/`.
- What is thrown, and the ghosts, are actors in states of their own, so drawing and saving them needed nothing new.
- Colours are chosen on the PC (`convert/src/look.rs`). A wall page is looked at as a whole: each family of hues
  has a ramp of the chip's colours, and a texel's step comes from how light it is against the rest of the page, so
  that stones and mortar stay apart. The title and the menus' painted pictures get the two colours of a cell from
  the original's colours. The pictures of things and actors, which are sprites in the original, still take each dot
  by itself (`colour` in `convert/src/main.rs`).
- The status bar's frame is drawn by the converter (`frame` in `convert/src/hud.rs`), not copied from the PC's
  painting, whose edges do not fall on the cells. Its letters and the percent sign are the painting's.
- BJ's face has four colours in each 8x8 cell, where hires allows two. Two are the cell's own in the bitmap; four
  hires sprites, numbers 4 to 7, add two more on top: black and brown on the upper half, black and light red on the
  lower, where black turns red once the face bleeds. The weapon uses sprites 0 to 3, above the bar. Each dot of the
  picture gets its colour by what it is (iris, white of the eye, hair, blood, skin by how light it is) and not by
  the nearest colour, which made the skin grey and the hair pink (`portrait` and `under_sprites` in `look.rs`). The
  skill faces in the menu are still two colours to a cell.
- A change of face copies 135 bytes of bitmap and colours and 256 bytes of sprites from the cartridge
  (`show_face` in `asm/hud.s`). All 22 faces take 3 KB in the status bar's data and 5.5 KB behind the program; both
  lay in room that was padding, so the cartridge is no fuller.

Casting at one ray per character and painting each height with its own routine are ideas from Kweepa's
[Wolf64](https://github.com/Kweepa/Wolf64). No code or data of it is used: its repository states no licence.

## Speed

Pictures a second on floor 1, PAL, stock C64, emulated cycles in VICE 3.8 including what the video chip takes, with
the actors and doors frozen. "Without sound and menus" is the cartridge as it was before they were added.

| | without sound and menus | now |
|---|---:|---:|
| turning at the start, every column painted | 14.5 | 14.2 |
| three other places, turning | 10.5 to 11.9 | 10.3 to 11.5 |
| standing at the start | 33.6 | 33.5 |
| standing, a busier place | 22.8 | 22.0 |

So 2 to 4% slower where much is painted, most of it the sound player. Reading the keys that walk, added since, takes
about 2% more. `check.py` prints its own figures, which are lower and vary more, as the actors are then moving and wherever its earlier tests left them. With a REU it has not
been measured again since the sound was added.

## Memory

| Address | What |
|---|---|
| `$0002-$00AF` | zero page |
| `$0200-$05E3` | bank copying, REU code, projectiles and ghosts |
| `$0801-$37DB` | code and tables |
| `$3800-$3FFF` | quarter squares |
| `$4000-$4FFF` | two screen memories, sprites |
| `$4D00-$4FED`, `$C538-$C5F7` | the sound player |
| `$5000-$5E61`, `$5F20-$5F6A` | the floor's tables |
| `$5E62-$5F1C` | the code that puts up the face |
| `$5F80-$5FFF`, `$7F80-$7FFF` | the sprites over the face |
| `$6000-$7F3F` | bitmap (the loader's place while loading) |
| `$8000-$9FFF` | wall textures |
| `$A000-$C537` | painters; the menus while they are up |
| `$C600-$CA4C` | variables |
| `$CB00-$CFFB`, `$F000-$F4D2`, `$FB00-$FFDD` | the rest of the code |
| `$D000-$D5FF` | the things near the player |
| `$E000-$EFFF` | map |
| `$F500-$FAFF` | actors |

**Room for code is nearly gone:** 36 bytes below the squares, 4 at `$CB00`, 28 at `$0400`, 28 at the top and 3
behind the floor's tables. More code needs more of what only runs at start-up moved into the loader, or code moved into banks. `$D600-$DFFF` is free for
data. `build/main.map` has the exact sizes.

## Check

```
python c64/test/check.py --vice <x64sc>
python c64/test/check.py --vice <x64sc> --reu
python c64/test/check.py --vice <x64sc> --all-floors
python c64/test/check.py --vice <x64sc> --gmod2
```

`check.py` needs Pillow (`pip install pillow`). `--vice` may be left out when `x64sc` is on the PATH or `X64SC` names it.

Runs VICE in warp mode through its monitor, starting from the `.crt`, and checks: the menus from the title into a game,
places against a floating point caster, video output, joystick, walls, doors, status bar, the face at different
health and its glances, pistol, space bar, mouse,
the keys that walk, things and actors drawn against the reference, every kind of pickup, blocking furniture, what guards and dogs do,
dying and starting over, secret walls, the menus in a game (options, controls, game over, difficulty, high scores),
saving and loading (and again in a second run of VICE), the statistics, a locked door and its key, the chain gun, the
elevator from floor 1 to 2 and to the secret floor, a late floor, a boss's two shapes and the end of an episode, the
knife and the weapon choice, a thrown needle, a boss backing away, the ghosts, a patrol at a door, the SID's
registers, and the timing. `--all-floors` also loads each floor and looks at its map, actors and walls; `--reu` also
checks the textures of every region. Pictures land in `c64/build/check/`.

The joystick is tested by pulling the lines of port 2 low from the machine's side, and the mouse by handing the
program made-up counter readings (with VICE's own mouse options only that nothing moves by itself was checked). The
monitor cannot press keys: `check.py` hands the program made-up readings of the keyboard's columns too. Apart from it,
once, key messages were sent to VICE's window: W A S D, the arrow keys, Shift with W, space, 2 and 3 came through its
keyboard and the program's own reading. **The keyboard in the menus and at the name of a high score has not been tried
by any check**, nor have the mouse and the keys together by hand. A real stick, mouse or keyboard on a real C64 has not been tried. On real hardware
the cartridge has only been started, on a C64 Ultimate; it has not been played there.

## Missing, and limits

Against `wolf-core` and the game:

- The sound has only been checked through the SID's registers; nobody has listened to it. How close it is to the
  original is not known. No digitised sounds, and no positional sound: enemies are as loud far off as near.
- A weapon is chosen with the keyboard only. With joystick or mouse the best one is used, and the knife when the
  rounds are gone.
- A rocket is always seen from the front, and it makes no noise when it strikes.
- Ghosts make straight for the player and do not find their way round walls; they stir within eight tiles.
- The end of an episode is a screen and the scores: no death camera, no run to the exit.
- On 11 floors the hardest difficulty has more actors than the 95 there is room for, and some of those only it has
  are left out.
- Enemies far from the player walk their rounds in a simpler way. Locked doors are not opened by them.
- Guards turn at the middle of a tile and only the four straight ways on their rounds; what they drop lies at the
  middle of its tile. Gunfire alerts nobody, as in `wolf-core`.
- The weapons have as many sprites as the pistol and the machine gun need. The outer edges of the chain gun's two
  largest flashes and of the knife's widest swing are cut off; the whole flash would take nine sprites of eight.
- Without a REU, 16 of a floor's wall pages are kept; the rest borrow the most similar one. With one, a far wall
  can change its look as the player crosses into another region. A floor with more than 64 pages shows some walls
  with another page either way.
- Coarse 8 by 4 blocks: a guard five tiles off is a handful of blocks, and fine detail on walls is hard to read.
- The screen is dark while a floor loads.
- Only `WL6` has been checked. `WL1` converts but has not been play-tested, and the mission packs have not been built.

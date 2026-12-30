# The face and the status bar

Under the view on the Commodore 64 is the status bar: floor, score, lives, BJ's face, health, ammunition, keys and weapon. This page
tells how it and the pictures in the menus got to where they are: each round, what was wrong with it and what was done. The work on the
face was done on 29 December.

The C64 pictures are screenshots from VICE, a program that imitates a C64, and not from a real machine. The face trials are the
exception: they were worked out on a PC. The PC's own pictures are there to compare with. **A trial was never released.** The game
graphics in the pictures belong to id Software.

- [The rule everything runs into](#the-rule-everything-runs-into)
- [The status bar, round by round](#the-status-bar-round-by-round)
- [The keys and the weapon](#the-keys-and-the-weapon)
- [The face](#the-face)
- [The menus and the other screens](#the-menus-and-the-other-screens)
- [What it cost, and what is left](#what-it-cost-and-what-is-left)

## The rule everything runs into

The C64 has 16 fixed colours. In its sharpest picture mode the screen is divided into squares of 8 by 8 dots, and **each square may use
only two of the colours**. The PC picks freely among 256. The face is only three squares wide, and an edge that runs through the middle
of a square takes one of its two colours with it.

A small program on the PC, the converter, turns the game's pictures into C64 pictures when the cartridge is built. Almost all the work
on this page was done in the converter.

## The status bar, round by round

![The status bar: the PC painting, the first version, three trials and the released bar](../tools/site/shots/hud-bar-rounds.png)

**1. The first version.** The PC's painted bar was converted as it was: every dot got the nearest C64 colour, then every square kept the
two that fitted best. The painting's edges fall anywhere, so the frame came out ragged. The face was a patchwork, and there was a purple
box behind the percent sign.

**2. Only face colours.** The face was allowed just black, brown, orange, the two reds and two greys, so that no square could turn blue
or white. It came out grey. A slip in the arithmetic had measured the face's colours and the C64's colours on two different scales, so
that grey looked like the best match.

**3. The slip and the purple box repaired.** With one scale the face got its skin back. The purple box came from letting a square use any
of the 16 colours, even ones it did not contain. Now it may only use colours that are there.

**4. The frame drawn anew.** Instead of converting the painting, the converter now draws the background, panels and lines itself, with
every edge where a square can show it. Only the lettering and the percent sign are taken from the painting. The letters are 9 dots high
and a square is 8, so one row is left out. A light line above the face, a leftover of the PC's frame, went too. The price: the painting's
shading and bevelled edges are gone.

**5. Released.** The frame from round 4, and a new face (below).

## The keys and the weapon

![The keys first with the PC's slot around them, and then by themselves](../tools/site/shots/hud-keys.png)

The PC draws a key inside a little slot. Two colours to a square could not hold both, and the keys became grey and purple mush. So only
the key's light dots are drawn: yellow for the gold key, grey for the silver one.

Even then the silver key was not clean, for three reasons:

- **A gap in the shaft.** The converter takes a dot as light by its red. Two dots of the silver shaft, a dim grey one and a blue glint,
  have too little. The silver key is now drawn with the gold key's shape.
- **A yellow top with both keys held.** The end of the gold key and the top of the silver one fell in the same square, which has no room
  for yellow, grey and the blue behind them.
- **A dark grey tooth at the bottom.** The silver key reached into the bar's lowest row of squares, where the frame already uses two
  colours.

Now each key has a square to itself, with an empty one between them. The price: a square is 8 dots high and the keys were 11, so both
have lost three dots of their length.

The weapon is a black shape, as it is in the PC's own bar. Other colourings were tried on the PC; none was better, so it was left alone.

## The face

![The face at four levels of health, first version and released](../tools/site/shots/hud-face-before-after.png)

The first version had one still picture for each of seven stages of health and one for death. The released one has all 22 faces of the
original.

### Getting more than two colours

The C64 can lay **sprites** on top of the picture: small pictures of one colour each that the video chip draws by itself. It has eight.
The weapon in your hand uses four, so the face got the other four: two side by side over the upper part and two over the lower. Every
square of the face then has four colours, two of its own and two from the sprites.

Which colours, and which dot gets which, took many tries:

![The PC's face and six trials that were not good enough](../tools/site/shots/hud-face-trials.png)

These are worked out on a PC, with a softer set of C64 colours than the emulator shows. Trial A is much like the face of round 4.

### What solved it

- **Colour by what a dot is, not by what is nearest.** The converter first sorts each dot of the original: iris, white of the eye, hair,
  blood, shadow, grey background or skin. An iris is blue, blood is red, and skin goes from brown to light red by how light it is,
  sharpened so that nose and mouth stay. [A side by side comparison](GRAPHICS.md#commodore-64-the-face).
- **Small things that matter count for more.** A dot of an eye counts 14 times as much as a dot of cheek, a dot of blood 20 times.
- **A loud colour in the wrong place costs extra.** One blue dot on a cheek is seen at once.
- **The computer tries everything.** For each square it tries every pair of the 16 colours as the square's own two, and keeps the best.
- **The sprite colours follow the health.** Black and brown above, black and light red below. From about half health, when he bleeds
  more, the black below turns red.
- **He looks about.** There are three looks for each stage of health. About every two thirds of a second the game takes the next from a
  short list, which is mostly straight ahead. [All 22 faces](../c64/README.md#what-is-in-it).

The automatic test of the game now also sets the health to different values and checks that the right face and sprites are on screen.

## The menus and the other screens

In the first menus every dot of a painted picture was first rounded to the nearest C64 colour, and each square then kept two of the
results. Faces and letter shapes were lost on the way. Now the two colours of a square are chosen straight from the PC's colours, the
same idea as for [the title picture](GRAPHICS.md#the-commodore-64-title-picture). Before choosing, the picture gets:

- more contrast, a little more light and sharper edges, with outlines counting for more;
- red aimed at the C64's red instead of its pink, and orange hair and light skin a step darker, so that they do not turn pink, grey or white;
- a wrong colour tone counted as worse than a wrong brightness.

### Headings

The letters of the heading hold together better, though blocks can still be seen.

![The main menu with its heading, before and after](../tools/site/shots/hud-menu.png)

### The statistics screen

![The statistics screen before, during a trial, and released](../tools/site/shots/hud-statistics.png)

BJ's picture stands on a dark blue-green background on the PC. The new method lightened it, and it showed as thin stripes around him.
That colour is now left as the screen's own background.

### The difficulty faces

![The four difficulty faces: the PC, the C64 before and the C64 as released](../tools/site/shots/hud-difficulty.png)

These use only face colours, like trial A. The faces are much cleaner, but at first not everything gained: white is not a face colour,
so the baby of the easiest level lost his white bonnet, and his yellow dummy too.

Now a square may also use white and light grey where at least a quarter of it is white on the PC, and there only those white dots can
come out white. Only the baby has such squares: in the bonnet, the dummy and the collar. The other three faces are as they were, dot for
dot. The squares beside his cheeks have less white than that. With white allowed there too, the cheeks turned into grey blocks, so the
bonnet's strings are still missing.

The dummy needs a third colour in its square, for the yellow knob. That is one sprite laid on top, the only one these faces have.

[More before and after pictures of portraits and headings](GRAPHICS.md#commodore-64-pictures-in-the-menus).

## What it cost, and what is left

- The face takes four of the eight sprites and about 8.5 KB, which fitted into unused room. The game is 1 to 3% slower.
- The new frame, keys and menu pictures cost nothing while you play: the colours are chosen when the cartridge is built.
- The knob of the baby's dummy takes one sprite and 64 bytes, on the screen where the difficulty is chosen.
- Square blocks can still be seen in the menus, with a stray coloured square here and there. The headings are better, not clean.
- The difficulty faces are still two colours to a square. The baby's bonnet has no strings.
- The keys in the status bar are shorter than the PC's.
- The small pictures for the episodes were tried with the new method, gained nothing and were left as they were.
- **None of this has been checked on a real C64.** A C64 Ultimate can also be given colours of the game's own; see
  [that part of the graphics page](GRAPHICS.md#c64-ultimate-the-games-own-colours).

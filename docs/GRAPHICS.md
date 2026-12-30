# How the graphics were made to look better

The original game draws its pictures in up to 256 colours. The PC version shows them as they are. The older machines cannot, so each
version converts them in its own way. This page shows what was tried, what worked and what did not.

The pictures here are screenshots from emulators (programs that imitate a machine), pictures worked out on a PC by the converters, and
trial pictures made along the way. Unless the text says that a picture is from an emulator or from the game running, the Commodore 64
comparisons are worked out on a PC. The game graphics in the pictures belong to id Software.

- [One view on four machines](#one-view-on-four-machines)
- [The Commodore 64 title picture](#the-commodore-64-title-picture)
- [Commodore 64: walls](#commodore-64-walls)
- [Commodore 64: things and enemies](#commodore-64-things-and-enemies)
- [Commodore 64: the status bar](#commodore-64-the-status-bar)
- [Commodore 64: the face](#commodore-64-the-face)
- [Commodore 64: pictures in the menus](#commodore-64-pictures-in-the-menus)
- [C64 Ultimate: the game's own colours](#c64-ultimate-the-games-own-colours)
- [Amiga 500: colours chosen for each floor](#amiga-500-colours-chosen-for-each-floor)
- [PC: 3D and voxel figures](#pc-3d-and-voxel-figures)

## One view on four machines

The same spot on the first floor. The Amiga 1200 keeps the game's 256 colours and draws the view with dots twice as big. The Amiga 500
has 16 colours in the view and bigger dots again. The Commodore 64 has 16 fixed colours and builds the view from blocks of 8 by 4 dots.

![The same spot on the PC, the Amiga 1200, the Amiga 500 and the Commodore 64](../tools/site/shots/method-machines.png)

The Amiga pictures are from the Copperline emulator and the Commodore 64 picture from the VICE emulator, not from real machines.

Why blocks on the C64: redrawing the whole view dot by dot would be far too slow. So the view's dots are set up once and never
changed, and the game only changes the colours. That is quick, and every block can have any of the 16 colours, but the blocks are large.

## The Commodore 64 title picture

The title picture is 320 by 200 dots in 256 colours. In its sharpest mode the Commodore 64 has the same number of dots, but only 16
colours, and only **two of them in each square of 8 by 8 dots**.

### 1. The first try: one dot at a time

**The problem.** Fit the picture to the machine.

**What was done.** Each dot got a C64 colour from a simple rule written by hand. Then each square was cut down to two colours.

![The original title picture and the first Commodore 64 version](../tools/site/shots/method-title-first.png)

**What did not work.** Where an outline, a letter and the background meet in one square, there are three colours and one has to go. The
lettering broke into grey blocks and colours ran past the outlines. The two steps, close up (worked out on the PC):

![The lettering before and after the limit of two colours in a square](../tools/site/shots/method-title-two-colours.png)

### 2. Choosing each square's two colours from the original

**The problem.** Picking a C64 colour for every dot first throws information away before the square's two colours are chosen.

**What was done.** The converter now tries every possible pair of colours in every square, and compares each pair with the original's true
colours. How alike two colours are is measured in a way that follows the eye ([OKLab](https://bottosson.github.io/posts/oklab/), by
Björn Ottosson), with more weight on getting the hue right. Before that it raises the contrast, sharpens a little, and lets dots on
outlines count for more. **This is what a normal build shows today.**

![The first version and what the build makes today](../tools/site/shots/method-title-default.png)

**What it cost.** Nothing on the C64: the work is done on the PC when the cartridge is built. The picture is better but still ragged, and
"AN" in the small print reads like "AI".

**What did not work.** Several ways of judging colours were tried on the PC. Weighing brightness heavily turned dark blue walls black.
Dithering (mixing two colours dot by dot to suggest a third) was not taken over. The C64's other mode, multicolor, allows four colours in
a square but halves the width. These trials used an older table of the C64's colours, so the shades differ a little.

![Six trial conversions of the title picture](../tools/site/shots/method-title-tries.png)

### 3. Sixteen colours of its own, on a C64 Ultimate

**The problem.** The C64's fixed colours have one dark grey, two blues and no good shades for skin or steel.

**What was done.** A C64 Ultimate (a modern remake of the machine) lets a program decide what its 16 colours look like. When built with
`--own-colours`, the converter makes a second title picture and finds 16 colours that suit it.

![The fixed colours and sixteen colours fitted to the picture](../tools/site/shots/method-title-ultimate.png)

Squares that held both lettering and plain background tended to give the background a letter's grey, which showed as boxes around the
title. So a dot in a flat area now counts twelve times as much as other dots. Over the whole picture, clearly wrong dots in flat areas
fell from 62 to 32 (of about 24,600).

![The lettering with and without extra weight on flat areas](../tools/site/shots/method-title-background.png)

**What it cost.** About 8 KB of the cartridge, nearly all of it the second picture. Still two colours to a square. An ordinary C64 and
the emulator show the fixed colours. These pictures are worked out on the PC. The colour change for the title has been run on a real
C64 Ultimate in an earlier version; the current one has not been confirmed there.

### 4. Let an image model redraw it flat

**The problem.** The original is shaded and grainy with soft outlines. Converted dot by dot, that becomes noise.

**What was done.** ChatGPT's image generation (an online service from OpenAI) was asked to redraw the picture with flat colours and hard
outlines. Only the **shapes** of the drawing are used. Its colours are thrown away later.

![A redrawing in four colours and one in four greys](../tools/site/shots/method-title-redraw-greys.png)

**What did not work.** The version in four greys was dropped: 330 of the 1,000 squares wanted more than two colours, against 177 for the
version in four colours. The model also kept only part of the instructions: it used more colours than asked for, turned the floor white
and the ceiling black, and broke the small print.

### 5. Segment Anything cuts out the things

**The problem.** A drawing in four colours shows where the shapes are, but not what colour anything should be.

**What was done.** [Segment Anything 2.1](https://github.com/facebookresearch/sam2) from Meta is a free model that runs on an ordinary
PC. Given a box or a few points, it returns exactly which dots belong to that thing. It was pointed, by hand, at the ceiling, both walls,
the floor, the door, the lamp, the man, the guard, the lettering and the company mark. Each thing then got its colours from the same place
in the original picture, merged down to 16 in all.

![The original, the redrawing, the things cut out, and the coloured result](../tools/site/shots/method-title-steps.png)

**What it cost.** The boxes and points are picked by hand for this one picture. The model only half caught the "3-D", which was put
right by hand. A newer version, SAM 3.1, can find things from a word such as "guard"; it has not been tried.

The small print is too small to survive a redrawing, so it is copied dot for dot from the original. The limit of two colours
still applies to the copy: where the N of "AN" shares a square with the company mark, part of the letter is lost and it reads
"AI".

![The small print: original, redrawn, copied, and with two colours to a square](../tools/site/shots/method-title-small-print.png)

The tool that does steps 5 and 6 is [picture-fit in Bevy Retro](https://github.com/kblood/bevy-retro/blob/main/docs/PICTURES.md). Here is the
same method on a picture of our own, from a Bevy Retro game. The last panel is an estimate of what sprites could add; they are not built.

![A painted harbour town; the flat redrawing with each thing marked; the result with two colours to a square; and with sprites added](../tools/site/picture-fit-town.png)

### 6. Fit the squares so that no line is lost

**The problem.** A square with three colours must still lose one. Taking the nearest colour lets a sleeve or the wall spill past its
outline.

**What was done.** The pair is chosen by how much damage it does. Losing an outline costs the most. Making a line a bit thicker costs
little. In a first test, lost outline dots fell from 172 to 1.

![A drawing, the nearest colours, and the fit that keeps the outlines](../tools/site/shots/method-title-outlines.png)

**What it cost.** Some lines are thicker. In the finished picture 300 of the 1,000 squares wanted more than two colours, and 2,466 of
64,000 dots differ from the version without the limit.

### Where it ended

![The title picture: normal and redrawn, on an ordinary C64 and on a C64 Ultimate](../tools/site/shots/method-title-result.png)

The redrawn title goes into the cartridge with `--title` and a picture file of your own ([how](C64-TITLE.md)). The file is made from the
game's art, so it is not part of the project: **a build without it shows the version from step 2.** On an ordinary C64 the colours are
fewer and lighter, and the two blues of the walls become one. This version has been checked in the emulator, not on a real machine.

**Tried or considered, and not used:**

- **Multicolor mode.** More colours in a square, but the small print turned to mush. A screen split between the two modes was only
  worked out on the PC.

  ![The small print in hires and in multicolor](../tools/site/shots/method-title-multicolor.png)

- **Sprites** (small movable pictures laid on top) for a third colour. About 60 would bring the differing dots from 2,466 to about 750.
  This is a calculation only: they would have to be moved down the screen with exact timing, and that is not written.
- **Changing colours while the screen is drawn**, using a C64 Ultimate's faster processor. Only worked out on the PC, never programmed.

## Commodore 64: walls

**The problem.** Each wall picture is shrunk to 16 by 16 blocks. Giving each block its nearest C64 colour on its own lost the mortar:
the dark blue stone and its joints became nearly one flat blue.

**What was done.** The converter looks at the whole wall picture. Each block first gets a colour family (grey, blue, brown and so on),
and each family has a row of C64 colours from dark to light. Which step a block gets depends on how light it is compared with the rest of
the same wall, with a little extra contrast and sharpening.

![Wall pictures: the original, before and after](../tools/site/shots/method-c64-walls.png)

In the game, at the same spots (VICE emulator):

![Blue stone and mossy stone in the game, before and after](../tools/site/shots/method-c64-walls-game.png)

**What it cost.** Nothing while playing: the colours are chosen when the cartridge is built.

**What did not work.** Not every wall is better. On a few plain blue walls light dashes turned black, one smooth tan door became speckled,
and from far away the gain is smaller than on the flat pictures.

## Commodore 64: things and enemies

**The problem.** Figures and furniture are 64 by 64 dot pictures in 256 colours, and every one of them has to fit on one cartridge.

**What was done.** Each is shrunk to 24 by 24. Each new dot is the average of the dots it covers, and is left empty if fewer than half of
them are part of the figure. It then gets one of the chip's colours.

![Six figures and things on the PC and on the C64](../tools/site/shots/method-c64-things.png)

**What it cost.** Faces, belts and other fine detail are largely lost. In return, all 281 pictures take about 35 KB.

One fault has been put right: bright red came out pink, because the converter used the chip's light red for it. Strong red now gets the
chip's plain red, and light red is kept for skin.

![A pool of blood and a red shield, in pink before and red after](../tools/site/shots/method-c64-red.png)

## Commodore 64: the status bar

Every round of the bar, the face and the menus, with pictures, is told in [The face and the status bar](C64-HUD.md).

**The problem.** The panel edges in the original painting do not fall on the C64's squares. Converted as it was, the bar had ragged
edges, stray coloured pieces and a purple box behind the percent sign.

**What was done.** The converter draws the panels and lines itself, exactly on the squares. From the painting it takes only the lettering
and the percent sign. The letters are one dot too tall for a square, so one row is left out.

![The status bar: the painting with the C64's squares, before and after](../tools/site/shots/method-c64-status-bar.png)

**What it cost.** The painting's shading and bevelled edges are gone. Before and after are screenshots from the VICE emulator.

**What did not work.** Converting the painting as it is (the middle picture).

## Commodore 64: the face

**The problem.** The face is only three squares wide. With two colours to a square it was a patchwork of blocks.

**What was done.** Four sprites of one colour each are laid on top of the picture. Every square then has four colours: two of its own and
two from the sprites above it.

![The face built from two layers](../tools/site/shots/method-c64-face.png)

The colours are also not simply the nearest ones. The converter first works out what each dot of the original **is** (iris, white of the
eye, hair, blood, shadow or skin) and gives each kind its own colour. Small but important dots, such as eyes and blood, count for many
times more.

![The face with nearest colours and with colours chosen by what each dot is](../tools/site/shots/method-c64-face-kind.png)

The middle picture was made for this page to show the difference; it was never a released version.

The earlier version also had a single still face for each stage of health. Now all 22 faces of the original are in: BJ glances to the
sides and gets worse as health drops.

![The face at each stage of health: original, before and after](../tools/site/shots/method-c64-face-health.png)

**What it cost.** Four of the machine's eight sprites, and about 8.5 KB, which fitted into unused space.

**What did not work.** Nearest colour for each dot gave grey skin and pink in the hair.

## Commodore 64: pictures in the menus

**The problem.** The painted portraits and headings lost faces and letter shapes when every dot was first rounded to a C64 colour.

**What was done.** The same method as for the title (step 2 above): the two colours of each square are chosen straight from the original
colours. The small faces for the difficulty levels get the colour rules made for faces.

![Two portraits, before and after](../tools/site/shots/method-c64-portraits.png)

![Two headings and a difficulty face, before and after](../tools/site/shots/method-c64-headings.png)

**What it cost.** Nothing while playing. Square blocks are still visible, and a few stray coloured squares remain.

## C64 Ultimate: the game's own colours

**The problem.** On an ordinary C64 the dark blue stone, the teal doors and the skin are far from the original.

**What was done.** The converted pictures stay exactly the same. While converting, the program notes which original colours are shown with
each of the 16 C64 colours, and on a C64 Ultimate sets each one to their average. Black and white are left as they are.

![The game in the chip's colours, in fitted colours, and on the PC](../tools/site/shots/method-c64-ultimate.png)

**What it cost.** 48 bytes of the cartridge. It needs a build with `--own-colours` and firmware 1.2.0 or later with the Command Interface
switched on. There is one set of colours for the whole screen.

**Not tested on the real thing:** the Ultimate pictures above are worked out on a PC by recolouring emulator screenshots. The colours in
the menus and the game have not been run on a real C64 Ultimate yet.

## Amiga 500: colours chosen for each floor

**The problem.** A standard Amiga 500 can afford 16 colours in the view, out of the 4,096 it can make. One fixed set would not suit
every floor.

**What was done.** For each floor the converter picks 14 colours that serve that floor's walls and things best (walls count three times),
and gives every dot the nearest one. The rest of the 16 go to ceiling, floor and border. There is no dithering. The Amiga 1200 version
simply keeps the game's 256 colours.

![The Amiga 1200 and the Amiga 500 side by side, with the colours chosen for some floors](../tools/site/shots/method-amiga-colours.png)

**What it cost.** Colours that are rare on a floor are lost: on floor 1 the yellow on the door's lock turns brown. The Amiga 500 also
draws a smaller view with bigger dots, which accounts for much of the difference you see.

There is no "before" picture: the method has been the same since the first Amiga 500 trial, so the Amiga 1200 is shown for comparison.

## PC: 3D and voxel figures

**The problem.** The characters are flat pictures that always turn towards the player, which shows at close range.

**What was done.** The desktop version can show animated 3D models instead. It can also build the same models out of small cubes
(voxels), about 64 to the height of a wall, the same coarseness as the original art. The cubes are made while the game runs and move with
the model's own animations.

![A guard as a flat picture, a 3D model and cubes](../tools/site/shots/method-pc-figures.png)

![Figures walking and standing in the three styles](../tools/site/shots/method-pc-figures-moving.png)

The models in these pictures were built by scripts in Blender (a 3D program), measured from the original pictures.

**What it cost.** **No models come with the project.** Without models of your own you get the flat pictures. It is for the desktop version
only, and although the figures are also drawn in a VR headset, that has not been tried with a real one. [More about the figures](FIGURES.md).

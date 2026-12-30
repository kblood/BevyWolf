# The C64 title picture

The title screen of the original is a 320x200 picture in 256 colours. A C64 hires bitmap allows two colours in each 8x8 cell, out of sixteen.
This is where the picture stands and how to get further. The steps that led here, with a picture of each, are in
[How the graphics were made better](GRAPHICS.md#the-commodore-64-title-picture).

## In the cartridge

By default the converter fits the title to the C64's colours by itself, picking the two colours of each cell from the original's colours. With `--own-colours` it also makes a second title picture with
sixteen colours of its own, which a C64 Ultimate with firmware 1.2.0 or later shows by setting its palette; see
[the C64 notes](../c64/README.md#own-colours-on-a-c64-ultimate). The palette switching for the title was run on a real
C64 Ultimate before the menus and the game got colours of their own; the changed routine has not been confirmed there.

| Converted by itself (the default) | From the redrawing (`--title`) |
|---|---|
| ![The title as a normal build converts it: ragged lettering](../tools/site/shots/c64-title-plain.png) | ![The redrawn title: clean outlines](../tools/site/shots/c64-title-redrawn.png) |

Both are screenshots from the VICE emulator, in the chip's ordinary colours.

A much better title is made from a redrawing (below) and given to the build as a file:

```
python c64/build.py --title out/cells.png --own-colours
```

With `--own-colours` a C64 Ultimate shows the picture in its own colours, if black is one of its sixteen or it has no more than fifteen. Without
that option, and on any other C64, each of its colours becomes one of the chip's sixteen, chosen so
that areas which meet stay apart where that costs little. The cells keep their two colours, so no outline moves.

## The redrawn title

Converting the picture automatically still leaves ragged lettering and dark, noisy areas. A trial that worked much better:

1. An image model redrew the title with four flat colours and clear outlines.
2. Segment Anything 2.1 cut out the ceiling, the walls, the floor, the door, the lamp, the man, the guard, the lettering and the company mark,
   each from a box or a few points picked by hand.
3. Each thing got its colours from the original picture, merged to sixteen in all.
4. The cells were fitted so that no outline is lost.

With two colours to a cell, about 2500 of the 64000 dots differ from the coloured drawing. About 60 one-colour sprites would bring that to about
750; they would have to be moved down the screen while it is drawn, which is not written.

The method, the tool and an example on a picture of our own are in Bevy Retro:
[docs/PICTURES.md](https://github.com/kblood/bevy-retro/blob/main/docs/PICTURES.md).

## Run it again

The list of things is [`c64/title-things.json`](../c64/title-things.json); it holds coordinates only. The files you work with are derived from
the game's own art and are not in the repository, which only has pictures that show the result and the steps. You need the title picture from
your copy and a redrawing of it.

```
python <bevy-retro>/tools/picture-fit/picture_fit.py title.png redrawing.png c64/title-things.json out
```

The result, `out/cells.png`, is a 320x200 picture of at most sixteen colours with two to a cell: give it to `c64/build.py --title`.

## Limits

- On a plain C64 the fixed colours are lighter and fewer than the picture's own: the two blues of the walls become one.
- The boxes and points are picked by hand for this one picture. SAM 3.1 finds things from a word and might spare that; it has not been tried.
- The redrawing is not exact. Look at the result before using it.

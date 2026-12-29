# The C64 title picture

The title screen of the original is a 320x200 picture in 256 colours. A C64 hires bitmap allows two colours in each 8x8 cell, out of sixteen.
This is where the picture stands and how to get further.

## In the cartridge now

The converter maps each dot to one of the C64's colours and then fits the cells. With `--own-colours` it also makes a second title picture with
sixteen colours of its own, which a C64 Ultimate with firmware 1.2.0 or later shows by setting its palette; see
[the C64 notes](../c64/README.md#a-title-in-its-own-colours-c64-ultimate). The palette switching has been run on a real C64 Ultimate. An ordinary
C64 and VICE show the usual picture.

## Tried on the PC, not yet in the cartridge

Converting dot by dot leaves colour running past the outlines, and dark, noisy areas. A trial that worked much better:

1. An image model redrew the title with four flat colours and clear outlines.
2. Segment Anything 2.1 cut out the ceiling, the walls, the floor, the door, the lamp, the man, the guard, the lettering and the company mark,
   each from a box or a few points picked by hand.
3. Each thing got its colours from the original picture, merged to sixteen in all.
4. The cells were fitted so that no outline is lost.

With two colours to a cell, about 2500 of the 64000 dots differ from the coloured drawing. About 60 one-colour sprites would bring that to about
750; they would have to be moved down the screen while it is drawn, which is not written.

The method, the tool and an example with pictures that may be shown are in Bevy Retro:
[docs/PICTURES.md](https://github.com/kblood/bevy-retro/blob/main/docs/PICTURES.md).

## Run it again

The list of things is [`c64/title-things.json`](../c64/title-things.json); it holds coordinates only. The pictures are derived from the game's own
art, so they are not in the repository: you need the title picture from your copy and a redrawing of it.

```
python <bevy-retro>/tools/picture-fit/picture_fit.py title.png redrawing.png c64/title-things.json out
```

The result, `out/cells.png`, is a 320x200 picture of at most sixteen colours with two to a cell. Putting it in the cartridge still takes a way to
give the converter a title picture from a file.

## Limits

- It needs a palette that can be set. On a plain C64 the colours would have to be snapped to the fixed sixteen, which has not been tried.
- The boxes and points are picked by hand for this one picture. SAM 3.1 finds things from a word and might spare that; it has not been tried.
- The redrawing is not exact. Look at the result before using it.

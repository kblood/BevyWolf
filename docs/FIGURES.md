# Characters as 3D and voxel figures

The desktop version can draw the characters in three styles:

- **Sprites**: the pictures from the game's files.
- **3D**: animated models.
- **Voxels**: the same models, made of small cubes.

**No models are included.** The program reads them from a folder of your own. Without models there are only the sprites.

![One guard three times: sprite, 3D figure, voxel figure](../tools/site/shots/figures-closeup.png)

The same guard at the same moment as a sprite, a 3D figure and a voxel figure (three screenshots, cut and put side by side).
Below, one scene in the three styles: a guard, General Fettgesicht and an officer. A figure's pose need not match the frame of
the sprite it stands in for.

| Sprites | 3D | Voxels |
|---|---|---|
| ![The scene with sprites](../tools/site/shots/figures-sprites.png) | ![The scene with 3D figures](../tools/site/shots/figures-3d.png) | ![The scene with voxel figures](../tools/site/shots/figures-voxels.png) |

This needs a desktop build and the files of Wolfenstein 3-D (`.WL1` or `.WL6`). A normal `cargo build --release` has it. The
browser, Amiga and Commodore 64 versions show sprites only.

## How to get the three styles

1. Put your models in a folder `actors` inside the data folder, or name another folder with `--figures`:

        bevywolf --data <folder> --figures <folder of models>

2. Open Change View, from the menu or with F5. It has a line `Characters: Sprites / 3D / Voxels`.
3. Up and Down move along the line. Enter accepts, Esc leaves things as they were.

The line is there only when at least one model was found. The choice is kept with the other settings.
`--characters sprites`, `--characters 3d` or `--characters voxels` chooses for one run. A [duel](DUEL.md) has no menu, so there
the kept choice or `--characters` decides.

The figures are also drawn in [a headset](VR.md). That has not been tried in a real headset.

## File names

One binary glTF file (`.glb`) for each character or shot, named as here, in lower case:

| File | Stands in for |
|---|---|
| `guard.glb` | the guard |
| `officer.glb` | the officer |
| `ss.glb` | the SS man, and the other player of a duel |
| `dog.glb` | the dog |
| `mutant.glb` | the mutant |
| `hans.glb` | Hans Grosse |
| `schabbs.glb` | Dr. Schabbs |
| `fakehitler.glb` | the false Hitler |
| `mechahitler.glb` | Hitler in his armour |
| `hitler.glb` | Hitler without it |
| `giftmacher.glb` | Otto Giftmacher |
| `gretel.glb` | Gretel Grosse |
| `fatface.glb` | General Fettgesicht |
| `needle.glb` | a thrown syringe |
| `rocket.glb` | a rocket |
| `fire.glb` | a fireball |

You do not need them all. A character without a file is shown as its sprite. Things, decorations and the weapon in your hand
are always pictures.

When models are found the log says how many, and where.

## What a model needs

- Animations with the names below. A model with no animation at all is never shown; the sprite is.
- A skeleton with the meshes skinned to it. The cubes need the skin weights.
- It faces +Z at rest and stands on the origin, which is between the feet. A shot has its origin in its middle.
- 2.336 m in the model is one tile across and the height of a wall. A model taller than that is made smaller, so that its head
  stays under the ceiling.
- Colours painted on the vertices. Textures and the colours of named materials are not used.

A material's name chooses how it looks:

| Name begins with | Look |
|---|---|
| `glow#rrggbb` | glows in that colour, without shading |
| `metal` | a little shiny |
| `glass` | see-through; set it to alpha blending too, so that its cubes are only a surface |
| anything else | matt |

## Animation names

| Name | Played | Without it |
|---|---|---|
| `Idle` | while standing, over and over | the figure keeps the pose it has; hidden parts are not recognised |
| `Walk` | while moving, over and over | the figure glides without moving its legs |
| `Attack` | at each attack | no attack is shown |
| `PainA` | when hit | no flinch |
| `PainB` | the other flinch | `PainA` is used |
| `Death` | once; its last moment is the body | the living are figures, but dying and dead are shown as sprites |
| `Fly` | a shot in the air, over and over | the shot does not move in itself |

`Fly` is for shots, the others for characters. Animations with other names are not played. The dog and the bosses never
flinch, so their models need no `PainA` or `PainB`.

## Joint names

| Joint | What it does |
|---|---|
| `spine` | It and all that hangs from it are the upper body, which can attack or flinch while the legs go on walking. |
| names that begin with `paw` | If they hang from `spine` it is an animal, and the whole body does one thing at a time. |
| names that begin with `flash`, or `ember` | The blow of an attack shows when one of them is first scaled above half size. |
| `syringe` | The blow is when it leaves the hand: when it is scaled away again. |
| `jaw` | The blow is the bite: the jaws at their widest, just before they first close. |
| `helmet` | Its cubes are made by themselves. |

Without `spine` the whole body does one thing at a time.

The game does its damage the moment an attack begins. The program therefore enters `Attack` just before the blow shows. If no
joint tells when that is, `Attack` plays from its start.

Parts that are not to be seen at first, such as muzzle flashes, blood or a gun not yet drawn, are hidden by scaling their joint
to almost nothing. A joint that is below half size at the start of `Idle` (or `Fly`) counts as hidden: its cubes are made by
themselves, and it does not count in the height.

A node of the file may have a custom property `stride` (in glTF, `extras`): the metres covered by one cycle of `Walk`. The legs
then keep pace with the floor. Without it `Walk` runs by the clock, which suits a figure that hovers.

## When something is missing

| What | Result |
|---|---|
| no folder, or no models in it | sprites only, and no choice in Change View |
| no file for one character | that character is a sprite |
| a file that cannot be read | a warning in the log; sprite |
| no animation at all | sprite |
| no `Death` | a warning; its dying and dead are sprites |
| parts without skin weights | a warning; among the cubes those parts stay smooth |

## How the voxel figures are made

There are no voxel files. The program makes the cubes from the same models while it runs, on background threads, the first time
Voxels is chosen. Until a model's cubes are ready, its character is shown as a sprite. Nothing is saved: they are made again
the next time the program runs.

- The mesh is taken in its rest (bind) pose. A cube is 3.65 cm of the model, about 64 cubes to the height of a wall.
- A closed part is filled. An open part, or one with a blended (see-through) material, has cubes along its surface only.
- Parts thinner than a cube, such as gun barrels and straps, still get cubes.
- A cube takes its colour from the vertex colours of the surface, and follows a bone, so the model's own animations move the
  cubes. Where two bones share a place, there is a cube on each.

## Testing

    bevywolf --data <folder> --script tests/figures.txt

[The script](../tests/figures.txt) needs the full game and a model for everyone on its first two floors. It keeps its pictures
in the current folder. In [a script](../src/script.rs), `characters voxels` changes the style, and `state` also tells the style
and how many figures stand.

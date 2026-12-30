# BevyWolf

BevyWolf runs the ten floors of the DOS shareware episode or all sixty floors of the registered game.
The desktop and browser versions use Rust and [Bevy](https://bevy.org) 0.20. The Amiga and Commodore 64
versions use renderers designed for each machine.

[Build for retro hardware](docs/BUILDER.md) · [How the graphics were made better](docs/GRAPHICS.md) · [Project history and sources](#how-bevywolf-developed) · [Other ports](docs/PORTS.md)

| PC (desktop version) | Commodore 64 (VICE emulator) |
|---|---|
| ![A mutant in a stone corridor, on the PC](tools/site/shots/pc-mutant.png) | ![An SS man and the machine gun, on the Commodore 64](tools/site/shots/c64-ss.png) |
| **Amiga 1200 (Copperline emulator)** | **Amiga 500 (Copperline emulator)** |
| ![A guard dog leaping, on the Amiga 1200](tools/site/shots/a1200-dog.png) | ![An SS man, on the Amiga 500](tools/site/shots/a500-game.png) |

These are screenshots of BevyWolf running, with scenes set up beforehand. The game graphics in them belong to id Software and
are not covered by this project's licence.

## Getting started

**No game data is included.** Put the files of your copy (`MAPHEAD`, `GAMEMAPS`, `VSWAP`, `VGAHEAD`, `VGADICT`, `VGAGRAPH`, `AUDIOHED`, `AUDIOT`,
ending in `.WL6` or `.WL1`) in a folder `assets` beside the program, or name another one with `--data`.

    cargo run --release -- --data C:\Games\WOLF3D

For A500, A1200, A4000 or C64, use [BevyWolf Builder](docs/BUILDER.md) with your own WL1 or WL6 files.
The [shareware build kits](docs/DEMO.md) also let you build a single target. The first release
will have separate Amiga builds. Our goal is one installation that selects the right engine for the machine.

| | |
|---|---|
| Arrow keys, W and S, mouse | walk and turn; Shift runs |
| A and D, or Alt with the left or right arrow | step aside |
| Ctrl, left button | fire |
| Space, E | open doors, push secret walls, work the lift |
| 1 to 4 | knife, pistol, machine gun, chain gun |
| Esc | menu |

`--map 9 --skill 3` begins on a floor (from 0) at once.

| The title screen on the PC | The main menu |
|---|---|
| ![The title screen](tools/site/shots/pc-title.png) | ![The main menu](tools/site/shots/pc-menu.png) |
| **An SS man, the machine gun firing** | **The boss Gretel Grosse, the chain gun firing** |
| ![An SS man by brick walls and banners](tools/site/shots/pc-ss.png) | ![Gretel Grosse firing back at the player](tools/site/shots/pc-gretel.png) |

Two players can fight each other on one network: `--host` on one machine and `--join <its address>` on the other. See
[Duel](docs/DUEL.md).

## Characters as 3D or voxel figures

A desktop build can show the characters as animated 3D models, or as the same made of small cubes, in place of their pictures. The
models are not part of the program: they are read from `--figures <folder>`, or else from `actors` inside the data folder, one GLB
file for each character. With them there, the Change View screen (F5) has the choice Sprites / 3D / Voxels (up and down), which is
kept with the other settings; `--characters sprites|3d|voxels` chooses for one run. Without them, or for a character whose file is
missing, the pictures are shown. What a model needs, and how the cubes are made of it, is in
[Figures](docs/FIGURES.md).

![One guard three times: the game's flat picture, a 3D figure and a figure of cubes](tools/site/shots/figures-closeup.png)

## Headset

A desktop build made with `cargo build --release --features vr` (on Windows this needs CMake) plays in a headset through OpenXR with `--vr`:
walk and look with your own head, aim with a controller, left stick walks, right stick turns in steps, trigger fires, grip opens,
the menu button opens the menu. It has **not been tried in a real headset yet**. Building, running, all controls and what is
untried are in [VR](docs/VR.md).

The XR crates are [bevy_oxr](https://github.com/kblood/bevy_oxr/tree/bevy-0.20-fixes) from our fork: Maximilian Hausen's port to
Bevy 0.20, [pull request 212](https://github.com/awtterpip/bevy_oxr/pull/212), with 14 commits of repairs and tests on top.
Those were written with AI help, come with tests against a fake runtime (not for every repair) and have never been tried in a real headset.

## Linux and browsers

Linux needs the headers of ALSA, udev, Wayland, X11 and xkbcommon to build (their names on Ubuntu are in
[build.yml](.github/workflows/build.yml)); then it is the same `cargo run`.

    rustup target add wasm32-unknown-unknown
    cargo install wasm-bindgen-cli --version 0.2.130 --locked
    sh web/build.sh                       # the page and the program, into dist/web
    python -m http.server -d dist/web     # a page from a file cannot load the program

The page asks for the files of your copy and keeps them in the browser; nothing is sent anywhere. A private copy may have them beside it in
`assets`. The words of the command line go into the address: `?map=9&skill=3`. The program is some tens of megabytes, a third of that if
the server compresses it.

## How BevyWolf developed

The dates below say when the work was done. The [repository history](https://github.com/kblood/BevyWolf/commits/main/)
shows when it was committed, which is sometimes later. Public releases are tracked separately.

| Date | Milestone |
|---|---|
| 24 Dec 2026 | The [first Rust and Bevy build](https://github.com/kblood/BevyWolf/commit/c1d3e81) separated game rules and file readers from the display. The [OPL2 rewrite](https://github.com/kblood/BevyWolf/commit/97badc2) followed the same day. |
| 25 Dec | [Desktop, browser and Amiga builds](https://github.com/kblood/BevyWolf/commit/428307d) shared the simulation. The Amiga needed a different way to draw the view. |
| 26 Dec | The [indexed Amiga renderer](https://github.com/kblood/BevyWolf/commit/abea5b2) drew directly into a palette buffer. The C64 went from [walking the first floor](https://github.com/kblood/BevyWolf/commit/1989e3f) to [a cartridge with menus, sound and saves](https://github.com/kblood/BevyWolf/commit/3010fe1). |
| 26 Dec | The [A500 floppy prototype](https://github.com/kblood/BevyWolf/commit/ff97951) fitted one floor into a 1 MB machine by using a smaller engine. |
| 27 Dec | Loading one floor at a time from disk brought all six episodes to the A500. The A500 and A1200 share conversion code and game rules. Both use Paula for music and effects. The C64 gained WASD controls. Local builds now also use the ten-floor WL1 set. |
| 28 Dec | Tools to [compare the C64 music](tools/MUSIC.md) with the original, and a trial of steadier voices that is still optional. |
| 29 Dec, work in progress | The C64 build can take a redrawn title picture from a file. The face in its status bar is animated, with four colours in each 8x8 cell. On a C64 Ultimate it can set the game's own colours; those in the menus and the game have not been run on a real one yet. The desktop version gained a [duel](docs/DUEL.md) for two players on one network. |
| 29–30 Dec, work in progress | The desktop version can show the characters as [3D or voxel figures](docs/FIGURES.md), read from a folder of the player's own. |
| 29–30 Dec, work in progress | A build for [headsets](docs/VR.md), through OpenXR. It has been run with a scripted stand-in only, not in a real headset. |

### Sources and clean-room method

The [core's own attribution](crates/wolf-core/src/lib.rs) traces the Rust port to WolfSharp-WebXR,
which derives from [Ben McLean's WolfSharp](https://github.com/BenMcLean/WolfSharp).
BevyWolf is licensed under [GPL-3.0-or-later](LICENSE). The game data is supplied separately.

Since 24 December 2026 our rule for changes to `wolf-core` and `src` has been to work from observed
behaviour, file formats, public hardware documentation and the credited WolfSharp projects.
The rule excludes id Software's original C source and C ports derived from it, including Wolf4SDL.
The earlier code and its upstream lineage have not had an independent provenance audit.

| Area | How it was implemented |
|---|---|
| Rules and menus | WolfSharp's XML definitions supplied map codes, sound and song numbers, exits and menu layouts. Its article layout informed the help reader. We chose movement speeds and timing by observing play. See [built-in definitions](crates/wolf-core/src/builtin.rs) and [screens](src/hud/screens.rs). |
| Graphics | The [VGA reader](crates/wolf-core/src/vga.rs) follows ModdingWiki's VGAGraph and Wolfenstein 3-D format descriptions. Decoded pictures were checked against the game files. |
| FM sound | One AI agent wrote a [behavioural specification with a source register](docs/OPL2-SPEC.md) from public OPL and IMF documentation. A separate agent implemented [the chip](crates/wolf-core/src/opl.rs) and [rendering](crates/wolf-core/src/render.rs) from that specification. Unspecified envelope and modulation details are documented approximations. This two-stage process applies to the audio rewrite. |
| Retro hardware | [Bevy Retro](https://github.com/kblood/bevy-retro) supplied the C64 SID effect fitting code. The Rust Amiga build uses its platform layer and [rust-amiga](https://github.com/kblood/rust-amiga) for hardware support. |

The [Danish development and licensing notes](docs/LICENSING.md) record the source policy and open questions.
The [history of other ports](docs/PORTS.md) explains how other authors distributed their work.

## What is where

| | |
|---|---|
| `crates/wolf-core` | file formats, rules, enemies, sound synthesis; no engine, all tested without one |
| `src` | what is seen, heard and pressed |
| `src/figures` | the characters as 3D models and as cubes, see [docs/FIGURES.md](docs/FIGURES.md) |
| `src/vr` | playing in a headset, see [docs/VR.md](docs/VR.md) |
| `web` | the page around the version for browsers |
| `amiga` | the same `src` for the Amiga, see [docs/AMIGA.md](docs/AMIGA.md) |
| [a500](a500/README.md), [a1200](a1200/README.md), `m68k` | C and assembly engines, shared rules and a Rust converter |
| [c64](c64/README.md) | 6502 engine, SID sound and cartridge converter |
| `tests` | scripts that play the program by itself |

## Testing

    cargo test --workspace
    bevywolf --data <folder> --script tests/tour.txt      # needs the full game; keeps its pictures in the current folder
    bevywolf --data <folder> --script tests/death.txt
    bevywolf --data <folder> --script tests/figures.txt   # needs the full game and the character models

A script presses keys, stands beside things, takes pictures and ends with an error if the game is not where it should be. The steps are
listed in [src/script.rs](src/script.rs).

## What differs from the original

The horizon is in the middle of the screen, not of the view above the status bar. Speeds, weapon timing and parts of the enemies' behaviour are own choices after the look of the game. The menus and the pages between floors follow the original's layout; there are no recorded demos, and the victory page shows the score instead of the averages.

# BevyWolf

BevyWolf runs the ten floors of the DOS shareware episode or all sixty floors of the registered game.
The desktop and browser versions use Rust and [Bevy](https://bevy.org) 0.20. The Amiga and Commodore 64
versions use renderers designed for each machine.

[Build for retro hardware](docs/BUILDER.md) · [Project history and sources](#how-bevywolf-developed) · [Other ports](docs/PORTS.md)

## Getting started

**No game data is included.** Put the files of your copy (`MAPHEAD`, `GAMEMAPS`, `VSWAP`, `VGAHEAD`, `VGADICT`, `VGAGRAPH`, `AUDIOHED`, `AUDIOT`,
ending in `.WL6` or `.WL1`) in a folder `assets` beside the program, or name another one with `--data`.

    cargo run --release -- --data C:\Games\WOLF3D

For A500, A1200, A4000 or C64, use [BevyWolf Builder](docs/BUILDER.md) with your own WL1 or WL6 files.
The [shareware build kits](docs/DEMO.md) also let you build a single target. The first release
will have separate Amiga builds. Our goal is one installation that selects the right engine for the machine.

| | |
|---|---|
| Arrow keys, WASD, mouse | walk and turn; Shift runs, Alt with the arrows steps aside |
| Ctrl, left button | fire |
| Space, E | open doors, push secret walls, work the lift |
| 1 to 4 | knife, pistol, machine gun, chain gun |
| Esc | menu |

`--map 9 --skill 3` begins on a floor (from 0) at once.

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

The dates below follow the [repository history](https://github.com/kblood/BevyWolf/commits/main/).
They record development milestones. Public releases are tracked separately.

| Date | Milestone |
|---|---|
| 24 Dec 2026 | The [first Rust and Bevy build](https://github.com/kblood/BevyWolf/commit/c1d3e81) separated game rules and file readers from the display. The [OPL2 rewrite](https://github.com/kblood/BevyWolf/commit/97badc2) followed the same day. |
| 25 Dec | [Desktop, browser and Amiga builds](https://github.com/kblood/BevyWolf/commit/428307d) shared the simulation. The Amiga needed a different way to draw the view. |
| 26 Dec | The [indexed Amiga renderer](https://github.com/kblood/BevyWolf/commit/abea5b2) drew directly into a palette buffer. The C64 went from [walking the first floor](https://github.com/kblood/BevyWolf/commit/1989e3f) to [a cartridge with menus, sound and saves](https://github.com/kblood/BevyWolf/commit/3010fe1). |
| 26 Dec | The [A500 floppy prototype](https://github.com/kblood/BevyWolf/commit/ff97951) fitted one floor into a 1 MB machine by using a smaller engine. |
| 27 Dec, work in progress | Loading one floor at a time from disk brought all six episodes to the A500. The A500 and A1200 share conversion code and game rules. Both use Paula for music and effects. The C64 gained WASD controls. Local builds now also use the ten-floor WL1 set. |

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
| `web` | the page around the version for browsers |
| `amiga` | the same `src` for the Amiga, see [docs/AMIGA.md](docs/AMIGA.md) |
| [a500](a500/README.md), [a1200](a1200/README.md), `m68k` | C and assembly engines, shared rules and a Rust converter |
| [c64](c64/README.md) | 6502 engine, SID sound and cartridge converter |
| `tests` | scripts that play the program by itself |

## Testing

    cargo test --workspace
    bevywolf --data <folder> --script tests/tour.txt      # needs the full game; keeps its pictures in the current folder
    bevywolf --data <folder> --script tests/death.txt

A script presses keys, stands beside things, takes pictures and ends with an error if the game is not where it should be. The steps are
listed in [src/script.rs](src/script.rs).

## What differs from the original

The horizon is in the middle of the screen, not of the view above the status bar. Speeds, weapon timing and parts of the enemies' behaviour are own choices after the look of the game. The menus and the pages between floors follow the original's layout; there are no recorded demos, and the victory page shows the score instead of the averages.

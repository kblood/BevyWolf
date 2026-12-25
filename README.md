# BevyWolf

Wolfenstein 3-D in Rust and [Bevy](https://bevy.org) 0.20: all sixty floors of the full game, or the ten of the shareware, from your own copy
of the game data. Formats, rules and the sound chip are written anew; no source of id Software was used. What was, and what that means,
stands in [docs/LICENSING.md](docs/LICENSING.md) (in Danish). The rules lean on [WolfSharp](https://github.com/BenMcLean/WolfSharp), hence GPL-3.0-or-later.

**No game data is included.** Put the files of your copy (`MAPHEAD`, `GAMEMAPS`, `VSWAP`, `VGAHEAD`, `VGADICT`, `VGAGRAPH`, `AUDIOHED`, `AUDIOT`,
ending in `.WL6` or `.WL1`) in a folder `assets` beside the program, or name another one with `--data`.

    cargo run --release -- --data C:\Games\WOLF3D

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

## What is where

| | |
|---|---|
| `crates/wolf-core` | file formats, rules, enemies, sound synthesis; no engine, all tested without one |
| `src` | what is seen, heard and pressed |
| `web` | the page around the version for browsers |
| `amiga` | the same `src` for the Amiga, see [docs/AMIGA.md](docs/AMIGA.md) |
| `tests` | scripts that play the program by itself |

## Testing

    cargo test --workspace
    bevywolf --data <folder> --script tests/tour.txt      # needs the full game; keeps its pictures in the current folder
    bevywolf --data <folder> --script tests/death.txt

A script presses keys, stands beside things, takes pictures and ends with an error if the game is not where it should be. The steps are
listed in [src/script.rs](src/script.rs).

## What differs from the original

The horizon is in the middle of the screen, not of the view above the status bar. Speeds, weapon timing and parts of the enemies' behaviour are own choices after the look of the game. The menus and the pages between floors follow the original's layout; there are no recorded demos, and the victory page shows the score instead of the averages.

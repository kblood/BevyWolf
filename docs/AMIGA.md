# Amiga build

The same `src` runs on the Amiga: [bevy-retro](https://github.com/kblood/bevy-retro) takes the place of Bevy's renderer and
[rust-amiga](https://github.com/kblood/rust-amiga) compiles it. The package for it is the folder `amiga`; `amiga/Cargo.toml` names the
place of bevy-retro on this computer, so change the three paths there if yours is elsewhere. rust-amiga lies beside bevy-retro.

Put your copy of the game data in `amiga/assets` (never part of this repository). Then:

    retro test pc amiga                 # the quick check: the Amiga's renderer, on the PC
    retro build amiga amiga             # for a 68040 or 68060 with FPU, and the BigMig core of the MiSTer
    retro build amiga amiga --cpu 68020 # any 68020 or better, without FPU: slow
    retro test amiga amiga              # thirty pictures in the emulator vamos

The result, with the data beside it, is in `amiga/retro/amiga`. Copy the whole folder. The first build compiles all of Bevy and takes long.

    bevywolf                            # 320 x 200
    bevywolf --coarse 2x1               # half as many pixels
    bevywolf --bench 200                # turns around on the first floor and says how many pictures a second

A picture of one moment of a script, for comparing machines:

    bevywolf --frames 58 --check --picture LAST.BMP --script tests/amiga.txt

## What is different

- Sound: a tone from Paula's four voices for each event, not the game's own sounds. No music.
- No mouse held in the window, no pictures from scripts except the last one.
- On AGA, run Workbench's `SetPatch` before starting the game to enable the 256-colour modes. The native 320×200
  screen uses two bitmaps in Chip RAM when memory allows, keeping the picture steady during updates. The game dithers to the colours
  available when AmigaOS opens a screen with fewer colours, such as a 32-colour ECS screen.

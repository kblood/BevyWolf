# Amiga build (bevy-retro)

The same source builds for the Amiga through [bevy-retro](https://github.com/kblood/bevy-retro) and `rust-amiga`.
`Cargo.toml` is for the PC. For the Amiga, use `Cargo.retro.toml` instead:

    cp Cargo.retro.toml Cargo.toml    # keep the PC one as Cargo.pc.toml first
    retro build amiga --cpu 68020     # 68020 runs on 68030 too; also 68040, 68060
    retro test amiga                  # thirty pictures without window, in vamos

`retro` expects `bevy-retro` and `rust-amiga` beside the repository (or `RETRO_AMIGA`/`RETRO_DOS`).
The program looks for the folder `assets` beside itself. Put your own copy of the game data there: it is never
part of this repository.

# Amiga build

This page covers the Rust build used on the A4000. For the smaller machines see
[A500](../a500/README.md) and [A1200](../a1200/README.md). The [release plan](BUILDER.md#release-plan)
explains how the three builds could share one installation.

| Floor 2: two guards, one firing | The control panel |
|---|---|
| ![Two guards, one firing, on the Amiga 4000](../tools/site/shots/a4000-guards.png) | ![The control panel on the Amiga 4000](../tools/site/shots/a4000-menu.png) |

Screenshots from the Copperline emulator (an A4000 with a 68040). The view of play was set up with the game's own test script.

The Amiga package uses the indexed renderer in [wolf-core](../crates/wolf-core/src/retro.rs) and shares the simulation, menus and HUD with the PC build. It casts one fixed-point ray per view column, scales wall columns and sprite runs, and draws directly into a 320×200 palette-index buffer. The Amiga backend passes that buffer to [rust-amiga](https://github.com/kblood/rust-amiga)'s indexed display. The Windows and web packages use the Bevy GPU renderer.

The package is in `amiga/`. Adjust the [bevy-retro](https://github.com/kblood/bevy-retro) and rust-amiga paths in `amiga/Cargo.toml` if you keep those projects elsewhere. The `retro` tool expects rust-amiga beside bevy-retro, or at the path in `RETRO_AMIGA`.

Put your own game files in `amiga/assets` before building. The tools copy them into the local build folder.

```text
retro test pc amiga                  # runs the indexed renderer without a window
retro run pc amiga                   # opens the indexed renderer in a Windows window
retro build amiga amiga              # 68040/68060 with FPU, including the MiSTer BigMig core
retro build amiga amiga --cpu 68020  # 68020 and later, including 68030, without an FPU
```

The last Amiga build is in `amiga/retro/amiga`. Keep the program and `assets` folder together. On AGA, run Workbench's `SetPatch` before launching it so AmigaOS can open a 256-colour screen. The AGA backend uses two bitmaps in Chip RAM when memory allows. The renderer requires a 256-colour mode and uses the game's palette, including palette changes for damage and death.

```text
bevywolf                                   # full 320×160 view above the bar
bevywolf --coarse 2x1                      # one ray for every two horizontal dots
bevywolf --view-size 240 --coarse 2x1      # smaller centered view, full-size status bar
bevywolf --bench 200 --log Bench.txt       # turn on the first floor and measure the whole frame
bevywolf --frames 58 --check --picture LAST.BMP --script tests/amiga.txt
```

`--view-size` takes a view width from 160 to 320 and rounds down to a multiple of 16. The height is half the width. `--coarse 2x2` also halves the scene's vertical resolution. `--bench` includes the screen update and uses a fixed simulation step of 1/35 second, excluding the first picture from timing. `--check` skips the screen and prints the final index-buffer checksum. `--picture` saves an indexed BMP.

The display code needs a rust-amiga with `paired_rows`. The program reserves 256 KiB of stack and uses some 60 KiB.

## Controls and game flow

The sign-on, title, credits and high scores cycle until you press a key. New Game lets you choose an episode and then a difficulty. The menu lets you resume or end the current game, switch AdLib effects, digitised sounds and music, adjust mouse sensitivity, and change the view size. Read This! shows the game data's help article when available and the controls otherwise. The level-ready screen, death dissolve, and level tally use the same timing on both renderers. Enter completes the tally early, then continues to the next floor or the episode results. Qualifying scores can be recorded when the run ends.

The arrow keys move and turn, Shift runs and turns faster, and Alt with the left or right arrow strafes. Use Ctrl to fire, Space to operate doors and switches, and 1–4 to select a weapon. The mouse turns and moves, the left button fires, and the right button enables strafing. WASD still works.

Esc opens the control panel during play.

| Key | Action |
| --- | --- |
| F1 | Read This! |
| F2 | Save game |
| F3 | Load game |
| F4 | Sound options |
| F5 | View size |
| F6 | Controls and mouse sensitivity |
| F7 | End game |
| F10 | Quit |

Each data set has ten save slots, its own high-score table, and persistent sound, view and mouse preferences. Saves from the earlier single-slot profile appear in slot 1. The Amiga stores its two most recent profile generations beside the executable, so the game volume needs to be writable to save. Windows uses `%LOCALAPPDATA%/BevyWolf`. The web build uses browser storage. Runs supplied with `--script` use a temporary profile.

The screens follow the original game's layout on a 320×200 page, with artwork and fonts from the player's VGAGRAPH archive. Places, colours and the layout of the help pages come from [WolfSharp](https://github.com/BenMcLean/WolfSharp)'s `WL6.xml` and `ArticleLayoutEngine`. The Control page is BevyWolf's own list of keys, saves are named by episode, floor and score, and there is no PC speaker, joystick or demo playback.

In both renderers a door's picture is fixed to the world: the handle is left of the lock seen from the south or west, and right of it seen from the north or east. As the panel moves into the wall, the visible texture moves with it. The indexed renderer keeps door jambs, the panel and the wall faces at their respective depths when it clips sprites.

## Game audio on Paula

Paula plays the digitised effects directly from VSWAP. Prepare the music and AdLib effects once on Windows from your own AUDIOHED/AUDIOT files. Run this from the repository root before building the Amiga package.

```text
cargo run --release -p bevywolf -- --data amiga/assets --prepare-amiga-audio
retro build amiga amiga
```

The converter writes signed, mono 11,025 Hz PCM into `assets/PAULA`. The cache is tied to the source archives and the renderer version. Keep it with your own game files. Copy both the cache and the matching archives when installing a build. Windows and web render their audio from the game data without this cache.

Paula uses two channels for a centered music stream and two for one positionable effect. Replacement follows the source priority when an AdLib header is known, with fallback priorities for other cues. Three queued 8 KiB music buffers and one 64 KiB effect buffer use 88 KiB of Chip RAM. The converted AdLib effects are preloaded into Fast RAM. Music is read a buffer at a time and doesn't reserve a whole song in RAM.

`--bench-audio` keeps playback on when running `--bench`. The report includes audio CPU time, the number of song starts and effect requests, and music queue underruns. `--bench-opl` times one second of live synthesis at the Windows render rate.

On the tested WL6 data, pre-rendering 27 songs and 22 AdLib effects took 12.44 seconds on Windows and produced 18.7 MiB. On the 50 MHz 68040 Copperline profile, live rendering of one second of the first-floor track cost 916 ms, so the Amiga uses the cache. The test game loaded 215 KiB of rendered effects in about 25 ms and queued each song in about 1 ms from the host-backed volume.

The 120-frame turn at 50 MHz measured 25.59 pictures/s without audio and 25.56 with it. Audio CPU time averaged 0.05 ms per frame with music and 0.09 ms in a run that also fired, changed menus, and started another floor. The 50 MHz 68030 without FPU measured 19.58 pictures/s with music. Copperline reported zero audio queue underruns during the level-change run and a 24-second intermission run. Comparing the Copperline recording with the source-derived PCM verified the intermission loop and stereo effect positioning. These timings and audio checks used the emulator and the tested WL6 files.

Recordings from the installed Amiga and Windows builds were also matched to the title, menu and first-floor music rendered from the same WL6 archive.

The indexed renderer uses one global game palette, so a custom data set using a separate palette for some wall pages can show different colours from the GPU renderer.

## Copperline 1.5.0 measurements

A4000 profile with AGA, NTSC and 128 MiB of accelerator Fast RAM. The first-floor turn used 30 pictures at the full view without coarse pixels. All rates below use emulated time, and phase timings are milliseconds per picture.

| CPU and emulator mode | Renderer | Pictures/s | Simulation | Draw | Display |
| --- | --- | ---: | ---: | ---: | ---: |
| 68040, 50 MHz, JIT | Previous mesh renderer | 3.20 | | 251.4 | 22.9 |
| 68040, 50 MHz, JIT | Indexed | 25.90 | 0.69 | 15.90 | 21.92 |
| 68040, 50 MHz, interpreter | Indexed | 17.08 | 2.10 | 31.01 | 25.16 |
| 68040, 60 MHz, JIT | Indexed | 31.07 | 0.57 | 13.09 | 18.43 |
| 68040, 100 MHz, JIT | Previous mesh renderer | 6.18 | | 125.7 | 17.1 |
| 68040, 100 MHz, JIT | Indexed | 39.35 | 0.35 | 7.93 | 17.06 |
| 68030, 50 MHz, JIT, no FPU | Indexed | 19.57 | 10.49 | 18.56 | 21.91 |
| 68020, 30 MHz, JIT, no FPU | Indexed | 12.06 | 18.36 | 32.50 | 31.88 |
| 68020, 14 MHz, JIT, no FPU | Indexed | 6.36 | 36.76 | 65.07 | 55.03 |

The longer 90-picture movement and turn test averaged 24.25 pictures/s on the 50 MHz 68040 with JIT. At that clock, `--coarse 2x1` cut scene drawing to 9.12 ms, giving 30.30 pictures/s. A 240-wide coarse view cut scene drawing to 5.79 ms and reached the same display cadence. The 30 MHz 68020 reached 15.34 pictures/s with the 240-wide coarse view.

With the shared front end and audio, the full-width 120-picture turn measured 25.53 pictures/s at 50 MHz on the 68040 and 19.57 on the 68030 without an FPU. The Amiga UI work took 0.06 and 0.09 ms per frame respectively, and the two runs had zero audio queue underruns. The no-FPU 68020 at 30 MHz averaged 11.89 pictures/s over 45 pictures with sound enabled.

The guest and Windows wall clocks run at different rates. In a pair of headless 120-picture runs on this Windows host, the 50 and 60 MHz profiles delivered approximately 25 and 21 pictures/s in host time, respectively. The installed shortcut uses the 50 MHz JIT profile. The 50 MHz interpreter run rendered 17.08 pictures/s in emulated time and about 2 pictures/s in host time. These measurements were made in Copperline and have yet to be verified on physical hardware.

## Display and simulation optimizations

The AGA display keeps one indexed shadow for each bitmap, using 125 KiB of ordinary RAM at 320×200. It compares scanlines first, then converts and writes only the 32-pixel groups that differ from that bitmap's previous contents. This also applies to the status bar. For `--coarse 2x1`, rows guaranteed to contain horizontal pairs use a 16-pixel transpose that writes the same 32-pixel planar groups. Menu, HUD and message rows use the full converter. The coarse setting remains a command-line option.

Add `--bench-display` to an Amiga benchmark to time conversion, Chip RAM writes, waiting for the safe message, and the displayed-message/palette/swap sequence separately. The probe stages plane words in Fast RAM, so its frame rate includes staging overhead. On the baseline 50 MHz 68040 probe these phases took 13.48, 10.81, 0.03 and 0.08 ms respectively. With the shadows alone, the timed Chip RAM writes fell to 5.97 ms and the ordinary display call fell from 22.56 to 19.59 ms. In coarse mode the paired converter reduced the measured conversion phase from 14.86 to 10.73 ms. The buffer waits were too small to justify a third bitmap.

The 64-pixel wall textures use precomputed source offsets for projected heights up to 160 rows. Taller walls and sprite runs use the general scaler. In the 50 MHz 68040 experiment, drawing only the exposed ceiling and floor down each column took 11.81 ms compared with 9.70 ms using row fills with the same wall scaler. The row fills remain. The sizing table and interest in paint-once columns were inspired by the [Wolf64 technical write-up](https://kweepa.itch.io/wolf64/devlog/1632375/tech-breakdown-for-wolf64).

On the baseline 30 MHz 68020 probe, actors took 14.88 ms, pickups 1.87 ms and automap exploration 0.50 ms per frame. The simulation now rejects distant candidates before squaring distances, skips inactive attack and pain timers, and reuses an actor's distance for sight, door and movement logic. Replacing the remaining soft float would require a fixed-point gameplay coordinate and timing representation, consistent collision and line-of-sight rounding, and conversion at the save, map-definition and GPU boundaries. That would need replay coverage around collision edges and enemy timing.

The following measurements use Copperline 1.5.0 with JIT, audio enabled and a 320×160 view, for 120 pictures turning on the first floor. The baseline uses the renderer from `abea5b2` with the timing probe disabled. Rates use emulated time, and the remaining columns are milliseconds per picture.

| CPU and clock | Pictures/s before → after | Simulation before → after | Draw before → after | Display before → after |
| --- | ---: | ---: | ---: | ---: |
| 68040, 50 MHz | 25.11 → 31.34 | 0.69 → 0.66 | 16.42 → 9.75 | 22.56 → 21.35 |
| 68030, 50 MHz, no FPU | 19.30 → 27.56 | 9.98 → 4.01 | 19.07 → 12.39 | 22.56 → 19.69 |
| 68020, 30 MHz, no FPU | 11.78 → 16.73 | 17.48 → 7.01 | 33.38 → 21.69 | 33.76 → 30.76 |
| 68020, 14 MHz, no FPU | 6.27 → 8.66 | 34.99 → 14.05 | 66.85 → 43.42 | 57.00 → 57.40 |

With `--coarse 2x1`, the 50 MHz 68040 went from 30.00 to 39.91 pictures/s, and the 14 MHz 68020 reached 11.09 pictures/s. The optimized 30 MHz 68020 probe measured 5.99 ms for actors and 0.29 ms for pickups. All full-detail benchmark runs produced the same indexed checksum. Eleven indexed picture comparisons covered turns, doors, pushwalls, damage, death, a boss fight and reduced views. Copperline viewport captures also matched in full-detail and coarse modes.

## Amiga 1200

This build does not fit a stock A1200. A separate program that does is in [`a1200/`](../a1200/README.md).

The figures above are from an A4000 profile with a JIT, which says little about an A1200: the row for a 14 MHz 68020 there is several times what the cycle-exact 68EC020 manages. The following were measured with Copperline 1.5.0's A1200 profile without JIT (14 MHz 68EC020, 2 MB Chip RAM, PAL), turning on the first floor for 30 pictures. Busier floors are slower, mostly in the simulation.

| Memory | Before | After |
| --- | --- | --- |
| 2 MB Chip only | does not start | does not start |
| + 4 MB Fast | does not start | 2.5 pictures/s |
| + 8 MB Fast | 1.3 pictures/s | 2.6 pictures/s |

A stock A1200 runs out of memory while reading the game files. The program alone takes about 1.5 MB and `VSWAP` another 1.5 MB.

With 8 MB of Fast RAM, in pictures per second:

| Options | Before | After |
| --- | ---: | ---: |
| (none) | 1.3 | 2.6 |
| `--coarse 2x1` | 1.7 | 3.5 |
| `--coarse 2x2` | 1.8 | 4.3 |
| `--view-size 240 --coarse 2x2` | 1.9 | 5.1 |
| `--view-size 160 --coarse 2x2` | 2.1 | 6.1 |
| standing still | 1.6 | 8.2 |
| standing still, `--coarse 2x2` | 2.0 | 8.7 |

Milliseconds per picture at full detail: simulation 106 to 47, drawing 315 to 214, display 328 to 116. Loading takes about 55 seconds, as before.

The same build on the A4000 JIT profiles, 60 pictures, PAL, full detail (`--coarse 2x1` in brackets): 68040 at 50 MHz 31.3 to 43.9 (34.2 to 49.8), 68030 at 50 MHz 27.2 to 40.3 (33.2 to 49.8), 68020 at 30 MHz 16.5 to 30.0 (20.8 to 34.5). The simulation on the 68040 rose from 0.7 to 1.1 ms, where a floating-point unit is quicker than reading the bits.

What made the difference:

- The 68020 and later converts pixels to bitplanes in hand-written assembly (in rust-amiga).
- With `--coarse` halving the rows, each pair is converted once and written twice. Comparing the pairs with `memcmp` cost more than it saved, so it happens only when the set of paired rows changes.
- A picture that would be the same as the last is neither drawn nor converted.
- Rays are cast again only when the viewer, a door or a moving wall has changed, and every other ray is met with its neighbours' wall face when both ended on the same one.
- Positions are turned into fixed point, and distant objects rejected, from the bits of the numbers. Soft-float comparisons made one step of a patrolling guard cost 14 ms.
- Floors are unpacked when they begin, and `VSWAP` is held once.

The indexed pictures are the same as before in all modes, and the game logic reaches the same state after every step of a long random replay. These are emulator measurements. Real hardware, and the 16-bit bus of a Zorro II memory card, have not been tried.

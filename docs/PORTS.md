# Wolfenstein 3-D on other machines

The original episode has served two purposes over the years. It let players try the game,
and it gave port authors a common set of maps to fit into very different machines.
These are examples we reviewed while planning distribution. The implementation sources
for BevyWolf are listed in the [README](../README.md#sources-and-clean-room-method).

## From DOS to stock home computers

* **1992.** Apogee released the first DOS shareware episode on 5 May.
  [RGB Classic Games](https://www.classicdosgames.com/game/Wolfenstein_3D.html) catalogues the
  revisions. Our local demo builds use the eight data files from shareware v1.4.
* **2017.** [Wolf3D for the C64 and C128](https://vitno.org/2017/05/26/wolfenstein-3d-has-been-ported-to-the-commodore-64128-with-supercpu/)
  used a SuperCPU accelerator. This hardware requirement matters when comparing it with later C64 releases.
* **July 2026.** [WolfSharp VR](https://benmclean.itch.io/wolfsharp) shipped with DOS shareware v1.4.
  Its engine reads the original files at runtime. Players provide the other episodes.
* **August–November 2026.** Kweepa's [Wolf64](https://kweepa.itch.io/wolf64) runs on a stock C64.
  It ships as a disk image or EasyFlash cartridge. The [technical notes](https://kweepa.itch.io/wolf64/devlog/1632375/tech-breakdown-for-wolf64)
  explain the memory tradeoffs behind remapped walls, smaller textures and a limit on active enemies.
* **December 2026.** Serpentchain's [Wolf500 v0.94b](https://serpentchain.itch.io/wolf500/devlog/1825762/wolf500-version-94b-update)
  offered an 880 KB ADF, a files archive and a WHDLoad package. [Coverage of the first episode](https://www.generationamiga.com/2026/11/13/wolfenstein-3d-on-an-unexpanded-amiga-500-is-now-a-reality-with-wolf500/)
  reports a 512 KB A500. File sizes alone say little about memory use during play.

## Two approaches to the registered game

[WolfensteinCGA](https://github.com/jhhoward/WolfensteinCGA/releases) offers separate shareware and
registered downloads. The registered version converts graphics from the player's installation.
[Michael P West's Nintendo 64 port](https://michaelpwest.itch.io/wolfenstein-3d-n64) lets the player
build a ROM in the browser using local files. The [Mega Drive project](https://haroldo-ok.itch.io/wolfenstein-3d-md)
also describes compilation from either WL1 or WL6.

For BevyWolf, the first release plan is a separate build for each machine. The
[builder](BUILDER.md) processes the player's files locally. Another project's release does
not establish what permissions apply to distribution of our converted game data.

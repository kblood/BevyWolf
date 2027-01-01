# Playing in a headset

The desktop version can be played in a headset through OpenXR. **It has not been tried in a real headset yet**, only with the
scripted stand-in described below; see [what is untried](#what-has-not-been-tried). The browser version has no headset
support: there is no WebXR.

## Building

    cargo build --release --features vr

A normal build has no headset support. The feature adds the XR crates of bevy_oxr, from
[kblood/bevy_oxr, branch `bevy-0.20-fixes`](https://github.com/kblood/bevy_oxr/tree/bevy-0.20-fixes), which Cargo fetches from
GitHub at one fixed commit (`c5aca44`), and the OpenXR loader. That branch is:

- [awtterpip/bevy_oxr#212](https://github.com/awtterpip/bevy_oxr/pull/212), Maximilian Hausen's port to Bevy 0.20, which is not
  merged or released;
- on top of it 14 commits of our own with repairs and tests, many of the repairs to what happens when a session or the runtime
  is lost or lacks something. They were written with AI help. They come with tests against a fake runtime, though not every
  repair has one. **They have never been tried in a real headset.**

On Windows the
loader is compiled from source into the program, which needs CMake (the one that comes with Visual Studio 2022 is found;
otherwise put CMake on the PATH or name it in the `CMAKE` variable). On Linux it is not built: the program loads the system's
OpenXR loader when it starts. Windows is the only system it has been built on.

Cargo fetches that repository for every desktop and browser build, also without the feature, as the lock file names it. Without
access to GitHub, and nothing fetched before, no such build works.

## Running

Start the OpenXR runtime of the headset and make it the active one (SteamVR, Meta Quest Link, Virtual Desktop and others do),
put the headset on, and, with the headset already connected to the PC,

    bevywolf --data <folder> --vr

The game looks for a headset once, when it starts. If none is there then, it is played on the screen until it is started
again.

The window shows what the head sees. Keys and mouse work as usual, except that moving the mouse forward and back does not walk, and
while a controller is tracked every shot goes where it points. Without a runtime or a headset the log says why, and the
game is played on the screen. It also goes on there when the runtime ends the session; after a lost session one new one is tried, if the
runtime allows it. There is no way back into the headset but to start the program again.

The game writes no log file of its own. To keep what it says, send it to one: `bevywolf --data <folder> --vr > vr-log.txt 2>&1`.

`--vr-scale` says how large the world is, as drawing units in a real metre; there are 4 to a tile. The usual 2 makes a tile 2 m
wide and a wall 2.4 m high. A smaller number makes the world larger. It goes from 0.5 to 2.4: your eyes stay as high as they are
in your room, and in a smaller world than that you would look over the walls.

## Controls

| Touch | Index | In play | In menus and on pages |
|---|---|---|---|
| left stick | left stick | walk, ahead being where you look | move |
| right stick | right stick | turn 30 degrees | move |
| trigger | trigger | fire; that hand holds the weapon from then on | choose |
| grip | grip | open a door, push a secret wall, work the lift | |
| A, X | A | the same | choose |
| B, Y | B | next weapon | back |
| menu button (left) | press the left stick | menu | back |

Virtual Desktop can be set to pass the controllers off as Index controllers. Then, going by the source of its runtime (not
tried), the left menu button does not open the menu; pressing the left stick does.

A simple controller (the plain OpenXR profile, one select and one menu button in each hand) is enough to get through: the right
select fires and chooses, the left select walks ahead (in menus it goes up the list, which wraps around), the right menu button
opens doors and the left one is the menu. There is no button for changing weapon. Turn with your body.

## How it plays

- Walking in your room walks in the game. A wall stops you, and the room shifts instead of letting the head through it.
- Your eyes are as high over the floor as they are in your room. A runtime that does not know the floor (no STAGE space in
  OpenXR) measures from about where the head was when it began or was last recentred; that point is then put at the height of
  the flat game's eye, half way up the wall.
- The shot goes the way the controller points, along the floor. A faint line goes from the hand towards the wall that the shot would
  reach; it stops 8 m out if the wall is farther off. The height that you aim at does not matter, as in the original.
- The status bar and the messages are on a panel below the line of sight. It stays put while you look around, comes after you
  when you turn well aside, and comes nearer where a wall is in its place. Menus and the pages between floors are on the same
  panel, larger and higher.
- Pain and pickups colour the whole view. When you die the view darkens; your head is not made to fall.
- Taking the headset off, or opening a menu of the runtime, brings up the game's menu (not in a [duel](DUEL.md), which does not
  wait). If that happens during "Get Psyched" or a death, the menu comes up when the floor is to be played,
  provided you are still away then.
- A trigger that chose "Back to Game" or left a page does not shoot until it is pulled again.
- A new high score is entered as PLAYER unless the name is typed on the keyboard.
- A [duel](DUEL.md) has no menu: the menu button twice, within two and a half seconds, closes the program.
- The size of the picture, set in "Change View", has no effect in the headset. The choice of [characters](FIGURES.md) on the same
  screen does work there (stick up and down).

## Without a headset

`--vr-fake` stands in for one: the window shows the two eyes side by side, and a script says where the head and the controllers
are and what is pressed on them. The steps (`head`, `hand`, `stick`, `pad`) are listed in [src/script.rs](../src/script.rs).

    bevywolf --data <folder> --vr-fake --map 0 --script "wait 30; head 0 1.6 0 45; wait 5; shot 01-turned.png; quit"

Two screenshots made this way, the left eye and the right eye side by side, the black margins cut off. The chain gun is at the
right hand, with the faint aiming line, and the status bar is on its panel. This is the simulation, not a picture from a headset.

![Simulated headset, both eyes: two guards, an SS man, the chain gun and the status panel](../tools/site/shots/vr-fake-sprites.png)

![Simulated headset, both eyes, with 3D figures](../tools/site/shots/vr-fake-3d.png)

## What has not been tried

Nothing has been run against a real OpenXR runtime or headset. In particular:

- the controller bindings of all three profiles, the aiming poses and the vibration;
- head tracking, the size of the world, comfort, and where the panel and the weapon sit;
- pausing when the headset is taken off, and a session that stops and starts again, or is lost and replaced;
- a runtime without a STAGE space, and the height of the eyes there;
- the frame rate;
- the [3D and voxel figures](FIGURES.md) in a headset;
- Linux, and a duel in a headset.

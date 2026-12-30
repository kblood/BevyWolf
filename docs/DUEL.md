# Duel: two players

Two copies of BevyWolf, one against the other, on the same network. It is in the desktop version only.

| One player sees the other firing | The other player's screen, at another moment |
|---|---|
| ![The other player, drawn as an SS man, firing](../tools/site/shots/duel-host.png) | ![The first player, holding a machine gun](../tools/site/shots/duel-joiner.png) |

The two screenshots are from two copies running on one PC.

    bevywolf --host --map 0              # on one machine
    bevywolf --join 192.168.1.20         # on the other, with the first one's address

The host picks the floor with `--map` (from 0); the other one follows. Both need the same game files (ten floors or sixty).
UDP port 19920 is used, or another one: `--port 20000` on the host and `--join 192.168.1.20:20000` on the other side. The host
must let that port in through its firewall; Windows asks the first time.

Either side may be started first. Until the two meet, the screen says that it is waiting or calling. `--join` takes an IPv4
address or the name of a machine. Without `--map` the floor is 0. `--skill` changes nothing in a duel.

- The floor has no guards. The other player looks like a man of the SS.
- The floor begins anew for both when the two meet, and again if one of them is restarted.
- Both begin with the knife, the pistol, 32 rounds and both keys. Weapons, ammunition and food lie where they always do; each
  player picks up their own, and they are back when that player begins again.
- Doors and secret walls are shared. The lift does not go and exit tiles do nothing.
- Whoever is shot begins again after a moment, far from the other one. Nobody can be hurt for two seconds after beginning, also when the floor begins anew.
- Nothing shows that a shot has hit until the other one falls.
- SCORE in the status bar is how many times you have got the other one. Treasure does not add to it. It starts over when another program joins.
- Lives do not run out and there is no score to reach: the duel goes on until somebody leaves.
- There is no menu, saving or loading, and the F keys do nothing. Sound, view and mouse are as last set in the ordinary game.
- Escape twice, within two and a half seconds, closes the program.

It is meant for people who trust each other on their own network: nothing checks that the other program is telling the truth.
It has not been tried over the internet.

## What is sent

Each program runs the floor for its own player and, some thirty times a second, sends one UDP packet of 35 bytes. Numbers of two
bytes have the low one first. Everything that must not be missed is a running total or a numbered list, so a lost packet costs
nothing. The format is small and uses whole numbers, so that a Commodore 64 Ultimate can speak it later; that is not written yet.

| Byte | What |
|---|---|
| 0–3 | `BWDL` |
| 4 | version, 1 |
| 5 | 1: alive; 2: moving |
| 6 | floor, from 0 |
| 7 | weapon, 0 knife to 3 chain gun |
| 8 | floors in the sender's game files |
| 9–10 | a number that is new each time the program starts |
| 11–12 | number of the packet, counting round from 65535 to 0; one that is not newer than the last is thrown away, unless nothing has been heard for three seconds |
| 13–14, 15–16 | east and south, in 256ths of a tile |
| 17–18 | the way looked: 1024 to the turn, 0 north, 256 west |
| 19 | health |
| 20 | which of the sender's lives this is |
| 21 | shots fired |
| 22 | times died; it starts at 0 again when another program takes the other one's place |
| 23 | which of the receiver's lives the damage is for |
| 24–25 | all the damage done to that life; it starts at 0 again when the other side's byte 20 changes |
| 26 | doors and walls worked so far |
| 27–34 | the last four of them, newest first, as (what, number): 1 door opened, 2 door closed, 3–6 wall pushed east, west, south, north |

Doors and secret walls are each numbered from 0 as they come in the map, row by row from the north-west corner. A place in
the list that has not been used yet holds 0, 0.

The one who shoots says whether the shot hit, and the one who is hit keeps count of their own health. A player who has said
nothing for three seconds is taken to be gone, and the host then takes a new one.

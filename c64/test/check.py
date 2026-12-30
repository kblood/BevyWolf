"""Runs the cartridge in VICE and checks what it draws against a floating point caster on the PC.

    python c64/test/check.py [--vice <x64sc>] [--poses 60] [--reu] [--gmod2]

Needs a built c64/build/. Writes pictures to c64/build/check/. All times are the emulated machine's."""

import argparse
import json
import math
import os
import pathlib
import random
import re
import socket
import struct
import subprocess
import sys
import time

here = pathlib.Path(__file__).resolve().parent
build = here.parent / "build"
sys.path.insert(0, str(here.parent))
from disk import empty_disk  # noqa: E402
PAL_HZ = 985248
C64 = [(0, 0, 0), (255, 255, 255), (104, 55, 43), (112, 164, 178), (111, 61, 134), (88, 141, 67), (53, 40, 121), (184, 199, 111),
       (111, 79, 37), (67, 57, 0), (154, 103, 89), (68, 68, 68), (108, 108, 108), (154, 210, 132), (108, 94, 181), (149, 149, 149)]

meta = json.loads((build / "meta.json").read_text())
grid = (build / "map.bin").read_bytes()
texture = (build / "tex.bin").read_bytes()
table = (build / "meta.bin").read_bytes()
wall_ns, wall_ew, door_tex, door_vert = (table[i:i + 64] for i in range(0, 256, 64))
heights = meta["heights"]
labels = {name.lstrip("."): int(at, 16) for _, at, name in (line.split() for line in (build / "main.lbl").read_text().splitlines())}
PUSHING = 64


class Vice:
    def __init__(self, exe, port=6502, reu=False, cartridge="bevywolf.crt", sound=("-sounddev", "dummy"), warp=True,
                 disk=None):
        self.reu = reu
        command = [exe, "-default", "-pal", *(["-warp"] if warp else []), *sound, "-binarymonitor", "-binarymonitoraddress",
                   f"ip4://127.0.0.1:{port}", *(["-reu", "-reusize", "512"] if reu else ["+reu"]),
                   *(["-8", str(disk)] if disk else []), "-cartcrt", str(build / cartridge)]
        self.process = subprocess.Popen(command, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        self.number = 0
        end = time.time() + 30
        while True:
            try:
                self.socket = socket.create_connection(("127.0.0.1", port), timeout=20)
                break
            except OSError:
                if time.time() > end:
                    self.process.kill()
                    raise
                time.sleep(0.3)

    def read(self, count):
        data = b""
        while len(data) < count:
            part = self.socket.recv(count - len(data))
            if not part:
                raise OSError("VICE closed the connection")
            data += part
        return data

    def call(self, command, body=b""):
        self.number += 1
        self.socket.sendall(struct.pack("<BBIIB", 2, 2, len(body), self.number, command) + body)
        while True:
            _, _, length, _, error, number = struct.unpack("<BBIBBI", self.read(12))
            answer = self.read(length)
            if number == self.number:
                if error:
                    raise RuntimeError(f"monitor command {command:#x} failed with {error:#x}")
                return answer

    banks = None

    def bank(self, at):
        """The chips are read and written through their own bank, everything else through the RAM's: the program may
        have RAM where the chips are, or the cartridge where RAM is, just when it is looked at."""
        if self.banks is None:
            data = self.call(0x82)
            place, self.banks = 2, {}
            for _ in range(struct.unpack_from("<H", data)[0]):
                size = data[place]
                number, length = struct.unpack_from("<HB", data, place + 1)
                self.banks[data[place + 4:place + 4 + length].decode()] = number
                place += size + 1
        return self.banks["io" if 0xd000 <= at < 0xe000 else "ram"]

    def get(self, at, count):
        return self.call(0x01, struct.pack("<BHHBH", 0, at, at + count - 1, 0, self.bank(at)))[2:]

    def word(self, at, size=2):
        return int.from_bytes(self.get(at, size), "little")

    hidden = 0  # 16: nothing is drawn over the walls; 32: the actors are not there

    def set(self, at, data):
        if at == 0x346:
            data = bytes([data[0] | self.hidden]) + data[1:]
        self.call(0x02, struct.pack("<BHHBH", 0, at, at + len(data) - 1, 0, self.bank(at)) + data)

    def poke_byte(self, at, value):
        self.set(at, bytes([value]))

    def go(self, seconds):
        self.call(0xaa)
        time.sleep(seconds)

    def joystick(self, value):
        """Port 2: 1 up, 2 down, 4 left, 8 right, 16 fire. VICE's joystick command does not reach the port when
        nothing is plugged in on the PC, so the lines are pulled low from the port itself (output, low)."""
        # Port A's bits 6 and 7 are the program's outputs; what it writes holds 0 in every other bit.
        # The interrupt borrows the lines of columns 0 to 2 for the keyboard and then puts them back as it found them:
        # a change in the middle of that would be lost, so it waits until the interrupt is through.
        while self.scanning():
            self.go(0)
        self.set(0xdc02, bytes([0xc0 | value]))

    def scanning(self):
        data = self.call(0x31, b"\0")
        place, pc = 2, None
        for _ in range(struct.unpack_from("<H", data)[0]):
            size, number, value = struct.unpack_from("<BBH", data, place)
            if number == 3:     # the program counter
                pc = value
            place += size + 1
        return labels["input_poll"] <= pc < labels["walk_keys"] or labels["stable"] <= pc < labels["stable"] + 10

    def display(self):
        data = self.call(0x84, struct.pack("<BB", 1, 0))
        head = struct.unpack_from("<I", data)[0]
        width, height, left, top, inner_w, inner_h = struct.unpack_from("<6H", data, 4)
        pixels = data[4 + head + 4:]
        return width, left, top, inner_w, inner_h, pixels

    def close(self):
        try:
            self.call(0xbb)
        except (OSError, RuntimeError):
            pass
        try:
            self.process.wait(10)
        except subprocess.TimeoutExpired:
            self.process.kill()

    def wait_pictures(self, more, limit=60):
        start = self.word(0x348)
        end = time.time() + limit
        while (self.word(0x348) - start) & 0xffff < more:
            if time.time() > end:
                raise TimeoutError("the program draws no pictures")
            self.go(0.02)
        if self.reu and self.word(labels["reuon"], 1):
            # the walls now come in the textures of the region the player is in
            global wall_ns, wall_ew, door_tex, texture
            wall_ns, wall_ew, door_tex = (self.get(labels[name], 64) for name in ("wall_ns", "wall_ew", "door_tex"))
            texture = self.get(0x9000, 4096)

    def cycles(self):
        """CIA 2's running count of the machine's cycles, which goes down."""
        return int.from_bytes(self.get(0xdd04, 2) + self.get(0xdd06, 2), "little")

    def wait_time(self, pictures, began=None):
        """wait_pictures, and no less of the game's time than at ten pictures a second: doors and whatever walks
        go by the clock, and pictures can come several times as fast."""
        began = self.cycles() if began is None else began
        self.wait_pictures(pictures)
        while (began - self.cycles()) & 0xffffffff < pictures * PAL_HZ // 10:
            self.go(0.02)

    def pose(self, x, z, angle):
        self.set(0x340, struct.pack("<HHH", x, z, angle))

    def screen(self):
        return self.get(0x4000 + 0x400 * self.get(0x352, 1)[0], 800)


def box(x, z, dx, dz, wall):
    """Where the ray meets the moving wall: (distance, met across x) or nothing."""
    left, top = wall["at"]
    enter, leave, across = -1e9, 1e9, True
    for axis, (origin, way, low) in enumerate(((x, dx, left), (z, dz, top))):
        if not way:
            if not low < origin < low + 1:
                return None
            continue
        a, b = sorted(((low - origin) / way, (low + 1 - origin) / way))
        if a > enter:
            enter, across = a, axis == 0
        leave = min(leave, b)
    return (enter, across) if 0 < enter < leave else None


def cast(x, z, angle, column, opened, pushed=None):
    """The reference: (height in half rows, texture byte, depth). pushed describes a wall on the move."""
    off = math.atan((column + 0.5 - 20) / 20 * 0.75)
    ray = angle / 1024 * math.tau + off
    dx, dz = math.cos(ray), math.sin(ray)
    tx, tz = int(x), int(z)
    step_x, step_z = (1 if dx > 0 else -1), (1 if dz > 0 else -1)
    delta_x, delta_z = abs(1 / dx) if dx else 1e9, abs(1 / dz) if dz else 1e9
    side_x = (tx + 1 - x if dx > 0 else x - tx) * delta_x
    side_z = (tz + 1 - z if dz > 0 else z - tz) * delta_z
    cell = grid[tz * 64 + tx]
    door = (1 if door_vert[cell & 127] else 2) if cell >= 128 else 0
    while True:
        across = side_x < side_z
        if across:
            distance, side_x, tx = side_x, side_x + delta_x, tx + step_x
        else:
            distance, side_z, tz = side_z, side_z + delta_z, tz + step_z
        cell = (pushed["map"] if pushed else grid)[tz * 64 + tx]
        if not cell or cell >= PUSHING and cell < 128:
            door = 0
            continue
        if cell < 128:
            if across:
                tex = meta["jamb"][1] if door == 2 else wall_ew[cell]
                place, mirror = z + dz * distance, dx < 0
            else:
                tex = meta["jamb"][0] if door == 1 else wall_ns[cell]
                place, mirror = x + dx * distance, dz >= 0
            u = int((place % 1) * 16)
            break
        number = cell & 127
        vertical = door_vert[number]
        door = 1 if vertical else 2
        middle = side_x - delta_x / 2 if vertical else side_z - delta_z / 2
        other = side_z if vertical else side_x
        if not (distance <= middle < other):
            continue
        place = z + dz * middle if vertical else x + dx * middle
        u = int((place % 1) * 256) - opened[number]
        if u < 0:
            continue
        u >>= 4
        # a door is not turned to face the viewer: the same texel at the same place from both sides
        mirror = False
        tex, distance = door_tex[number], middle
        break
    if pushed:
        hit = box(x, z, dx, dz, pushed)
        if hit and hit[0] < distance:
            distance, across = hit
            if across:
                tex, place, mirror = wall_ew[pushed["kind"]], z + dz * distance - pushed["at"][1], dx < 0
            else:
                tex, place, mirror = wall_ns[pushed["kind"]], x + dx * distance - pushed["at"][0], dz >= 0
            u = int((place % 1) * 16)
    depth = distance * math.cos(off)
    wanted = 160 * 10 / 9 / 4 / max(depth, 0.2)
    height = min(heights, key=lambda h: abs(h - wanted))
    return height, tex | (u ^ 15 if mirror else u), depth


def column_colours(height, tex):
    top = 20 - height // 2
    out = []
    for half in range(40):
        at = half - top
        if 0 <= at < height:
            v = (at * 32 + 16) // (2 * height)
            out.append(texture[v * 256 + tex])
        else:
            out.append(11 if half < 20 else 12)
    return out


def cells(screen):
    """40 columns of 40 half rows from 800 bytes of screen memory."""
    return [[screen[(half // 2) * 40 + x] >> (0 if half & 1 else 4) & 15 for half in range(40)] for x in range(40)]


def picture(columns, scale=8):
    from PIL import Image
    image = Image.new("RGB", (40, 40))
    image.putdata([C64[columns[x][y]] for y in range(40) for x in range(40)])
    return image.resize((40 * scale, 40 * scale // 2), Image.NEAREST)


def open_places(count):
    """Places the player can stand in: open cells, away from their walls."""
    reached, todo = set(), [(meta["start"][0] >> 8, meta["start"][1] >> 8)]
    while todo:
        x, z = todo.pop()
        if (x, z) in reached or 0 < grid[z * 64 + x] < 128:
            continue
        reached.add((x, z))
        todo += [(x + 1, z), (x - 1, z), (x, z + 1), (x, z - 1)]
    free = sorted((x, z) for x, z in reached if not grid[z * 64 + x])
    chance = random.Random(3)
    return [(x * 256 + chance.randrange(70, 186), z * 256 + chance.randrange(70, 186), chance.randrange(1024)) for x, z in chance.sample(free, count)]


def things_over(columns, x, z, angle, opened, gone=(), actors=()):
    """Draws the floor's things into a reference picture, as floating point has them. Returns the blocks they cover."""
    t = meta["texels"]
    look = angle / 1024 * math.tau
    seen = []
    standing = [(tx + .5, tz + .5, pic) for number, (tx, tz, pic, give) in enumerate(meta["things"]) if number not in gone]
    for tx, tz, pic in standing + list(actors):
        dx, dz = tx - x, tz - z
        depth, aside = dx * math.cos(look) + dz * math.sin(look), dz * math.cos(look) - dx * math.sin(look)
        if .25 <= depth < 12 and abs(aside) <= depth + .5:
            seen.append((depth, aside, pic))
    walls = [cast(x, z, angle, c, opened)[2] for c in range(40)]
    covered = set()
    for depth, aside, pic in sorted(seen, reverse=True):
        far = int(depth * 16) / 16
        left, top, width, height, *texels = meta["pictures"][pic]
        zoom, tall = 20 / .75 / far, 160 * 10 / 9 / 4 / far
        for c in range(40):
            u = math.floor((c + .5 - 20 - aside * zoom) * t / zoom + t / 2 - left)
            if not 0 <= u < width or far >= int(walls[c] * 16) / 16:
                continue
            for half in range(40):
                v = math.floor((half + .5 - 20) * t / tall + t / 2 - top)
                if 0 <= v < height:
                    colour = texels[u * ((height + 1) // 2) + v // 2] >> (0 if v & 1 else 4) & 15
                    if colour != 4:
                        columns[c][half] = colour
                        covered.add((c, half))
    return covered


def open_line(x, z, dx, dz, steps):
    return all(not 0 < grid[(z + dz * k) * 64 + x + dx * k] for k in range(1, steps + 1))


def gone_things(vice):
    bits = vice.get(labels["taken"], 64)
    return {i for i in range(len(meta["things"])) if bits[i // 8] >> (i % 8) & 1}


def check_things(vice, out, failures):
    """What stands on the floor, against the reference."""
    from PIL import Image
    places = []
    for tx, tz, pic, give in meta["things"]:
        for angle, (dx, dz) in ((0, (1, 0)), (256, (0, 1)), (512, (-1, 0)), (768, (0, -1))):
            stand = (tx - 2 * dx, tz - 2 * dz)
            if not grid[stand[1] * 64 + stand[0]] and not grid[(tz - dz) * 64 + tx - dx]:
                places.append(((stand[0] * 256 + 128 + 30 * dz, stand[1] * 256 + 128 - 30 * dx, (angle + 40) % 1024), pic))
                break
    chosen = {pic: place for place, pic in places}
    chosen = list(chosen.values())[:12]
    vice.set(0x346, b"\4")
    right = covering = right_covering = 0
    worst = 1600
    sheet = Image.new("RGB", (660, 170 * len(chosen)), (255, 0, 255))
    for row, place in enumerate(chosen):
        vice.pose(*place)
        vice.set(labels["health"], b"\x64")    # so that food stays where it is
        vice.set(labels["ammo"], b"\x63")
        vice.wait_pictures(3)
        opened = vice.get(0x740, 64)
        x, z = place[0] / 256, place[1] / 256
        wanted = [column_colours(*cast(x, z, place[2], c, opened)[:2]) for c in range(40)]
        gone = gone_things(vice)
        covered = things_over(wanted, x, z, place[2], opened, gone)
        screen = cells(vice.screen())
        same = sum(a == b for c in range(40) for a, b in zip(screen[c], wanted[c]))
        right += same
        worst = min(worst, same)
        covering += len(covered)
        right_covering += sum(screen[c][h] == wanted[c][h] for c, h in covered)
        sheet.paste(picture(screen), (0, 170 * row))
        sheet.paste(picture(wanted), (340, 170 * row))
    sheet.save(out / "things.png")
    share, over = right / (len(chosen) * 16), right_covering * 100 / max(covering, 1)
    print(f"things, {len(chosen)} places: {share:.1f}% of blocks as the reference (worst picture {worst / 16:.1f}%), "
          f"{over:.1f}% of the {covering} blocks the things cover")
    if share < 90 or over < 75 or covering < 200:
        failures.append("the things are drawn wrong")


def check_pickups(vice, failures):
    """Walking onto each kind of thing that gives something."""
    vice.set(0x346, b"\0")
    things = meta["things"]
    used = set()

    def stand_on(give, **before):
        number = next(i for i, t in enumerate(things)
                      if t[3] == give and i not in used and i not in gone_things(vice))
        for name, value in before.items():
            poke(vice, name, value, 3 if name == "score" else 1)
        vice.pose(things[number][0] * 256 + 128, things[number][1] * 256 + 128, 0)
        vice.wait_pictures(3)
        gone = number in gone_things(vice)
        if gone:
            used.add(number)
        return gone, {name: peek(vice, name, 3 if name == "score" else 1) for name in ("health", "ammo", "weapon", "lives", "score")}

    kinds = {t[3] for t in things}
    results = []

    def expect(what, got, want):
        results.append(f"{what} {'ok' if got == want else f'WRONG: {got}, not {want}'}")
        if got != want:
            failures.append(f"picking up: {what}")

    for give, amount, name in ((1, 4, "dog food"), (2, 10, "food"), (3, 25, "first aid")):
        if give in kinds:
            taken, now = stand_on(give, health=100)
            expect(f"{name} left at full health", (taken, now["health"]), (False, 100))
            taken, now = stand_on(give, health=50)
            expect(name, (taken, now["health"]), (True, 50 + amount))
    taken, now = stand_on(4, ammo=99)
    expect("clip left with 99 rounds", (taken, now["ammo"]), (False, 99))
    taken, now = stand_on(4, ammo=95)
    expect("clip", (taken, now["ammo"]), (True, 99))
    if 6 in kinds:
        taken, now = stand_on(6, ammo=8, weapon=1)
        expect("machine gun", (taken, now["ammo"], now["weapon"]), (True, 14, 2))
        poke(vice, "weapon", 1)
    score = 0
    for give, points in ((7, 100), (8, 500), (9, 1000), (10, 5000)):
        if give in kinds:
            taken, now = stand_on(give)
            score += points
            expect(f"treasure {points}", (taken, now["score"]), (True, int(str(score), 16)))
    taken, now = stand_on(7, score=0x039900, lives=3)
    expect("a life at 40,000", (now["score"], now["lives"]), (0x040000, 4))
    if 11 in kinds:
        taken, now = stand_on(11, health=30, ammo=10, lives=3)
        expect("extra life", (taken, now["health"], now["ammo"], now["lives"]), (True, 100, 35, 4))
    print("picking up: " + ", ".join(results))

    # A blocking thing stops the player at the edge of its tile.
    for tx, tz, _, _ in things:
        if grid[tz * 64 + tx] == 65 and not grid[tz * 64 + tx - 1] and not grid[tz * 64 + tx - 2]:
            break
    vice.pose(tx * 256 - 256, tz * 256 + 128, 0)
    vice.wait_pictures(2)
    vice.joystick(1)
    vice.wait_pictures(25)
    vice.joystick(0)
    vice.wait_pictures(2)
    at = vice.word(0x340) / 256
    print(f"a blocking thing in tile {tx}: the player stops at {at:.2f}")
    if not tx - 0.5 < at <= tx - 0.25:
        failures.append("a blocking thing does not block")


def moving_wall(vice):
    """The wall on the move, as the reference wants it."""
    on = vice.get(labels["push_on"], 1)[0]
    if not on:
        return None
    way = [(1, 0), (-1, 0), (0, 1), (0, -1)][vice.get(labels["push_dir"], 1)[0]]
    gone = vice.word(labels["push_pos"]) / 256
    home = vice.word(labels["push_home"]) - labels["map"]
    return {"at": (home % 64 + way[0] * gone, home // 64 + way[1] * gone), "kind": vice.get(labels["push_kind"], 1)[0],
            "map": vice.get(labels["map"], 4096)}


def secret_places():
    """For each secret wall the player can push: (where to stand, the angle, the cell, the way)."""
    places = []
    for x, z in meta["secrets"]:
        for angle, (dx, dz) in ((0, (1, 0)), (512, (-1, 0)), (256, (0, 1)), (768, (0, -1))):
            if all(not grid[(z + dz * k) * 64 + x + dx * k] for k in (-1, 1, 2)):
                places.append(((int((x + .5 - .8 * dx) * 256), int((z + .5 - .8 * dz) * 256), angle), (x, z), (dx, dz)))
                break
    return places


def check_pushwalls(vice, out, failures):
    place, (x, z), (dx, dz) = secret_places()[0]
    vice.pose(*place)
    vice.wait_pictures(3)
    vice.set(0x346, b"\4")  # nothing moves by itself
    vice.joystick(16)
    vice.wait_pictures(3)
    vice.joystick(0)
    vice.wait_pictures(2)
    on = vice.get(labels["push_on"], 1)[0]
    print(f"secret wall at ({x}, {z}) pushed: {'moving' if on else 'not moving'}")
    if not on:
        failures.append("the secret wall cannot be pushed")
        print("  state:", {n: peek(vice, n) for n in ("u", "trigger", "using", "gun_time", "weapon", "target")},
              "at", [vice.word(0x340 + 2 * i) for i in range(3)], "lines", vice.get(0xdc00, 4).hex())
        return
    from PIL import Image
    sheet = Image.new("RGB", (660, 170 * 4), (255, 0, 255))
    worst, wrong, seen = 1600, 0, 0
    # straight on and at a slant, at four stages
    for row, gone in enumerate((40, 180, 300, 450)):
        vice.set(labels["push_pos"], struct.pack("<H", gone))
        for turn in (0, 70, -90):
            stand = (place[0] - dx * 120 + dz * turn // 2, place[1] - dz * 120 - dx * turn // 2, (place[2] + turn) % 1024)
            if grid[(stand[1] >> 8) * 64 + (stand[0] >> 8)]:
                stand = (place[0], place[1], stand[2])
            vice.pose(*stand)
            vice.wait_pictures(3)
            wall = moving_wall(vice)
            opened = vice.get(0x740, 64)
            screen = cells(vice.screen())
            wanted = [column_colours(*cast(stand[0] / 256, stand[1] / 256, stand[2], c, opened, wall)[:2]) for c in range(40)]
            same = sum(a == b for c in range(40) for a, b in zip(screen[c], wanted[c]))
            worst = min(worst, same)
            colp, colt = vice.get(0x7c0, 40), vice.get(0x6a0, 40)
            for c in range(40):
                height, tex, _ = cast(stand[0] / 256, stand[1] / 256, stand[2], c, opened, wall)
                wrong += abs(colp[c] - heights.index(height)) > 1 or colt[c] >> 4 != tex >> 4
                seen += 1
            if not turn:
                sheet.paste(picture(screen), (0, 170 * row))
                sheet.paste(picture(wanted), (340, 170 * row))
    sheet.save(out / "pushwall.png")
    print(f"the wall on its way, {seen // 40} pictures: {wrong} of {seen} columns with the wrong height or texture; "
          f"at worst {worst / 16:.1f}% of blocks as the reference")
    if wrong > seen * 0.03 or worst < 1280:
        failures.append("the moving wall is drawn wrong")
    vice.set(labels["push_pos"], struct.pack("<H", 450))
    vice.set(0x346, b"\0")
    vice.wait_pictures(40)
    now = vice.get(labels["map"], 4096)
    there = [now[(z + dz * k) * 64 + x + dx * k] for k in range(3)]
    print(f"after its way: the three cells hold {there}")
    if vice.get(labels["push_on"], 1)[0] or there[0] or there[1] or there[2] != grid[z * 64 + x]:
        failures.append("the secret wall does not come to rest")
    vice.pose(*place)
    vice.wait_pictures(2)
    vice.joystick(1)
    vice.wait_pictures(25)
    vice.joystick(0)
    vice.wait_pictures(2)
    at = struct.unpack("<HH", vice.get(0x340, 4))
    print(f"walking into the opening ends at ({at[0] / 256:.2f}, {at[1] / 256:.2f})")
    if (at[0] - place[0]) * dx + (at[1] - place[1]) * dz < 500:
        failures.append("the opening cannot be walked into")


def peek(vice, name, size=1):
    return int.from_bytes(vice.get(labels[name], size), "little")


def poke(vice, name, value, size=1):
    vice.set(labels[name], int(value).to_bytes(size, "little"))


def bar_number(vice, column, places):
    """What the status bar shows in these places, read back from the bitmap."""
    glyphs = (build / "hud.bin").read_bytes()[-11 * 16:]
    text = ""
    for c in range(column, column + places):
        shown = vice.get(0x6000 + 22 * 320 + c * 8, 8) + vice.get(0x6000 + 23 * 320 + c * 8, 8)
        digit = next((n for n in range(11) if glyphs[n * 16:n * 16 + 16] == shown), None)
        text += "?" if digit is None else "" if digit == 0 else str(digit - 1)
    return text


def snapshot(vice, path):
    """What the video chip shows of the game, without the weapon's sprites; those over BJ's face stay."""
    vice.set(0xd015, b"\xf0")
    vice.wait_pictures(3)
    snapshot_screen(vice, path)
    vice.set(0xd015, b"\xff")


def snapshot_screen(vice, path):
    from PIL import Image
    width, left, top, inner_w, inner_h, pixels = vice.display()
    palette = vice.call(0x91, b"\x01")
    colours, at = [], 2
    for _ in range(struct.unpack_from("<H", palette)[0]):
        size = palette[at]
        colours.append(tuple(palette[at + 1:at + 4]))
        at += size + 1
    image = Image.new("RGB", (width, len(pixels) // width))
    image.putdata([colours[p] for p in pixels[:width * (len(pixels) // width)]])
    image = image.crop((left, top, left + inner_w, top + inner_h)).resize((inner_w * 2, inner_h * 2), Image.NEAREST)
    image.save(path)


def tap(vice, value, pictures=2):
    vice.joystick(value)
    vice.wait_pictures(pictures)
    vice.joystick(0)
    vice.wait_pictures(2)


def wait_ticks(vice, more, limit=60):
    """Waits for this many 50ths by the program's own clock. A count of pictures can be very little time: with
    nothing to draw there are several pictures to a 50th."""
    last, passed, end = peek(vice, "frames"), 0, time.time() + limit
    while passed < more:
        if time.time() > end:
            raise TimeoutError("the program's clock stands still")
        vice.go(0.02)
        now = peek(vice, "frames")
        passed, last = passed + (now - last & 255), now


def check_face(vice, failures):
    """BJ's face: its sprites are those of the face the bar says it shows, it goes with the health, and he looks about."""
    sprites = (build / "faces.spr").read_bytes()
    looks, wrong = set(), []
    for health, band in ((100, 0), (40, 3), (5, 5), (100, 0)):
        poke(vice, "health", health)
        for _ in range(12 if health < 100 else 40):
            vice.wait_pictures(5)
            # the machine may be stopped in the middle of a change of face: then look again a moment later
            for _ in range(3):
                face = peek(vice, "hud_face")
                shown = vice.get(0x5f80, 128) + vice.get(0x7f80, 128)
                there = shown == sprites[face * 256:face * 256 + 256] and vice.get(0xd02d, 1)[0] & 15 == (2 if face >= 9 else 0)
                if there:
                    break
                vice.wait_pictures(1)
            if face // 3 != band:
                wrong.append(f"health {health} shows face {face}")
            if not there:
                wrong.append(f"the sprites of face {face} are not in place")
            looks.add(face % 3)
    pointers = list(vice.get(0x43fc, 4))
    print(f"face: looks seen {sorted(looks)}, sprite pointers {pointers}, sprites on {vice.get(0xd015, 1)[0]:#04x}; "
          f"{wrong[0] if wrong else 'as the health says'}")
    if wrong or len(looks) < 3 or pointers != [0x7e, 0x7f, 0xfe, 0xff] or vice.get(0xd015, 1)[0] & 0xf0 != 0xf0:
        failures.append("the face in the status bar is wrong")


def check_bar_and_gun(vice, out, failures):
    vice.pose(*meta["start"])
    vice.wait_pictures(20)
    shown = [bar_number(vice, 1, 3), bar_number(vice, 5, 7), bar_number(vice, 13, 2), bar_number(vice, 21, 3), bar_number(vice, 26, 3)]
    print(f"status bar: floor {shown[0]}, score {shown[1]}, lives {shown[2]}, health {shown[3]}, ammo {shown[4]}")
    if shown != ["1", "0", "3", "100", str(peek(vice, "ammo"))]:
        failures.append("the status bar shows other numbers")
    snapshot(vice, out / "bar-and-pistol.png")
    before, idle = peek(vice, "ammo"), vice.get(0x43f8, 1)[0]
    vice.joystick(16)
    vice.wait_pictures(1)
    firing = vice.get(0x43f8, 1)[0]
    snapshot(vice, out / "pistol-fired.png")
    wait_ticks(vice, 40)        # a shot takes 17: time enough for a second one, if holding gave one
    vice.wait_pictures(2)
    vice.joystick(0)
    vice.wait_pictures(3)
    after = peek(vice, "ammo")
    print(f"fire, held: ammo {before} to {after}, weapon picture {idle} to {firing} and back to {vice.get(0x43f8, 1)[0]}, "
          f"bar says {bar_number(vice, 26, 3)}; sprites on: {vice.get(0xd015, 1)[0]:#04x}")
    if after != before - 1 or firing == idle or vice.get(0x43f8, 1)[0] != idle or bar_number(vice, 26, 3) != str(after):
        failures.append("the pistol does not fire once for one press")
    poke(vice, "ammo", 0)
    tap(vice, 16)
    if peek(vice, "ammo"):
        failures.append("an empty pistol fired")
    knife = peek(vice, "weapon")
    poke(vice, "ammo", 8)
    poke(vice, "weapon", 1)      # poked rounds do not bring the pistol back, picked up ones do
    if knife != 0:
        failures.append("without ammunition the knife is not taken out")


def check_mouse(vice, failures):
    """The mouse's counters and buttons made up: the program reads them from memory while bit 3 of flags is set."""
    def move(potx, poty, steps=1, dx=0, dy=0, buttons=0):
        """Counts the counters on by dx and dy (in the mouse's half steps) a few times over, slowly enough to be read."""
        for step in range(steps):
            potx, poty = (potx + dx) % 128, (poty + dy) % 128
            poke(vice, "fake_potx", potx)
            poke(vice, "fake_poty", poty)
            poke(vice, "fake_buttons", buttons)
            vice.wait_pictures(1)
        vice.wait_pictures(2)
        return potx, poty

    def begin():
        vice.set(0x346, b"\x08")
        vice.wait_pictures(3)    # the step from the real counters to the made-up ones is taken here
        vice.pose(*meta["start"])
        vice.wait_pictures(2)

    start = tuple(meta["start"])
    at = (64, 64)
    poke(vice, "fake_potx", at[0])
    poke(vice, "fake_poty", at[1])
    poke(vice, "fake_buttons", 0)
    begin()
    at = move(*at, steps=4, dx=20)
    right = vice.word(0x344)
    at = move(*at, steps=8, dx=-20)
    left = vice.word(0x344)
    begin()
    at = move(*at, steps=4, dy=10)
    ahead = vice.word(0x340) - start[0]
    at = move(*at, steps=8, dy=-10)
    back = vice.word(0x340) - start[0]
    ammo = peek(vice, "ammo")
    at = move(*at, buttons=16)
    at = move(*at)
    fired = ammo - peek(vice, "ammo")
    number, (door_x, door_z, vertical) = next((i, d) for i, d in enumerate(meta["doors"])
                                              if not grid[(d[1] - 1 + d[2]) * 64 + d[0] - d[2]])
    vice.pose(*((door_x * 256 - 160, door_z * 256 + 128, 0) if vertical else (door_x * 256 + 128, door_z * 256 - 160, 256)))
    vice.set(0x740 + number, b"\0")
    vice.set(0x700 + number, b"\0")
    at = move(*at, buttons=1)
    at = move(*at)
    vice.wait_pictures(25)
    door = vice.get(0x740 + number, 1)[0]
    vice.set(0x346, b"\0")
    vice.wait_pictures(3)    # the step back to the real counters is a move of the mouse: let it pass
    print(f"mouse (made-up counters): 40 steps right turn to {right}, 80 left to {(left - 1024) if left > 512 else left}, "
          f"20 ahead walk {ahead} 256ths, 40 back to {back}; left button fires {fired} shot, right button opens the door to {door}/255")
    if not (100 <= right <= 130 and 894 <= left <= 924 and 100 <= ahead <= 200 and -200 <= back <= -100 and fired == 1 and door > 200):
        failures.append("the mouse does not work")


def check_keys(vice, failures):
    """The keys that walk, put where the reading of the keyboard goes while bit 3 of flags is set: this tries what the
    program makes of the keys, not the reading of the matrix. keycol holds columns 0, 1, 2, 6 and 7."""
    w, a, s, left_shift = ((1, bit) for bit in (0x02, 0x04, 0x20, 0x80))
    d, right_shift, right, down = (2, 0x04), (3, 0x10), (0, 0x04), (0, 0x80)
    start = tuple(meta["start"])

    def hold(*keys, stick=0):
        """256ths of a tile ahead, steps of angle to the right, and the program's pace, 256ths for each 50th."""
        columns = [0] * 5
        for column, bit in keys:
            columns[column] |= bit
        vice.pose(*start)
        vice.wait_pictures(2)
        if stick:
            vice.joystick(stick)
        vice.set(labels["keycol"], bytes(columns))
        vice.wait_pictures(2)
        pace = 0
        for _ in range(2):      # the greater of two: it may be looked at just before it is doubled
            vice.wait_pictures(1)
            pace = max(pace, peek(vice, "pace"))
        vice.set(labels["keycol"], bytes(5))
        if stick:
            vice.joystick(0)
        vice.wait_pictures(2)
        x, z, angle = struct.unpack("<HHH", vice.get(0x340, 6))
        way, turn = start[2] / 1024 * math.tau, (angle - start[2] + 512) % 1024 - 512
        return ((x - start[0]) * math.cos(way) + (z - start[1]) * math.sin(way)), turn, pace

    def sign(value):
        return (value > 1) - (value < -1)

    vice.set(labels["keycol"], bytes(5))
    poke(vice, "fake_buttons", 0)
    poke(vice, "fake_space", 0)
    vice.set(0x346, b"\x08")
    vice.wait_pictures(3)
    print("keys (made-up matrix readings), 256ths of a tile ahead, steps of angle to the right, pace:")
    for name, keys, stick, ahead, turn in (
            ("nothing", (), 0, 0, 0), ("W", (w,), 0, 1, 0), ("S", (s,), 0, -1, 0), ("A", (a,), 0, 0, -1), ("D", (d,), 0, 0, 1),
            ("up", (right_shift, down), 0, 1, 0), ("down", (down,), 0, -1, 0), ("left", (right_shift, right), 0, 0, -1),
            ("right", (right,), 0, 0, 1), ("A and D", (a, d), 0, 0, 0),
            ("left shift", (left_shift,), 0, 0, 0), ("left shift W", (left_shift, w), 0, 1, 0),
            ("right shift W", (right_shift, w), 0, 1, 0), ("left shift S", (left_shift, s), 0, -1, 0),
            ("stick ahead", (), 1, 1, 0), ("stick right", (), 8, 0, 1), ("stick ahead and W", (w,), 1, 1, 0)):
        got = hold(*keys, stick=stick)
        paced = 28 if "shift" in name and ahead else 14
        good = (sign(got[0]), sign(got[1]), got[2]) == (ahead, turn, paced)
        print(f"  {name:18} {got[0]:6.0f} {got[1]:5} {got[2]:4}{'' if good else '   WRONG'}")
        if not good:
            failures.append(f"keys: {name}")
    # a stick to one side and a key ahead: both count
    vice.pose(*start)
    vice.wait_pictures(2)
    vice.set(labels["keycol"], bytes([0, 0x02, 0, 0, 0]))
    vice.joystick(8)
    vice.wait_pictures(3)
    vice.joystick(0)
    vice.set(labels["keycol"], bytes(5))
    vice.wait_pictures(2)
    x, z, angle = struct.unpack("<HHH", vice.get(0x340, 6))
    print(f"  W with the stick to the right: from {start} to {(x, z, angle)}")
    if (x, z) == start[:2] or angle == start[2]:
        failures.append("keys: the stick and the keys do not go together")
    # the real reading again: rows held low from port 1's side are no keys, whichever column is drawn
    vice.set(0x346, b"\0")
    vice.wait_pictures(3)
    vice.set(0xdc01, b"\0")
    vice.set(0xdc03, b"\xee")     # all rows but the mouse's two buttons
    vice.wait_pictures(3)
    seen, stop = vice.get(labels["keycol"], 5), peek(vice, "stopkey")
    vice.set(0xdc03, b"\0")
    vice.wait_pictures(3)
    lines = vice.get(0xdc00, 1)[0] & 0xc0, vice.get(0xdc02, 1)[0]
    quiet = vice.get(labels["keycol"], 5)
    print(f"  rows low without a column: keys {seen.hex()}, Run/Stop {stop}; nothing down: {quiet.hex()}; "
          f"port A's bits 6 and 7 {lines[0]:#04x}, outputs {lines[1]:#04x}")
    if any(seen) or stop or any(quiet) or lines != (0x40, 0xc0):
        failures.append("keys: the reading of the matrix leaves something wrong")


def check_space(vice, failures):
    """The space bar opens a door and closes it again. Its bit is put where the chips' reading would go."""
    number, (door_x, door_z, vertical) = next((i, d) for i, d in enumerate(meta["doors"])
                                              if not grid[(d[1] - 1 + d[2]) * 64 + d[0] - d[2]])
    vice.pose(*((door_x * 256 - 160, door_z * 256 + 128, 0) if vertical else (door_x * 256 + 128, door_z * 256 - 160, 256)))
    vice.wait_pictures(3)

    def press():
        vice.set(0x346, b"\x08")
        poke(vice, "fake_space", 16)
        vice.wait_pictures(2)
        poke(vice, "fake_space", 0)
        vice.set(0x346, b"\0")
        vice.wait_pictures(25)
        return vice.get(0x740 + number, 1)[0]

    ammo = peek(vice, "ammo")
    first, second = press(), press()
    print(f"space bar at a door: {first}/255 open, pressed again: {second}/255, ammo {ammo} to {peek(vice, 'ammo')}")
    if first < 210 or second > 40 or peek(vice, "ammo") != ammo:
        failures.append("the space bar does not work the door")


ACTOR_ARRAYS = ("actor_xl", "actor_xh", "actor_zl", "actor_zh", "actor_kind", "actor_face", "actor_state", "actor_health",
                "actor_react", "actor_wait", "actor_shoot", "actor_pain", "actor_walk", "actor_moved", "actor_time", "actor_health_hi")
STAND, PATROL, CHASE, DYING, DEAD = range(5)


def check_actors(vice, out, failures):
    """Guards and dogs: what they notice, what they do, what happens to them and to the player."""
    count = len(meta["actors"])
    size = {name: count for name in ACTOR_ARRAYS}
    results = []

    def expect(what, good, got):
        results.append(f"  {what}: {got}{'' if good else '   WRONG'}")
        if not good:
            failures.append(f"actors: {what}")

    def actor(number, name):
        return vice.get(labels[name] + number, 1)[0]

    def place(number, x, z, **values):
        values.update(actor_xl=int(x * 256) & 255, actor_xh=int(x), actor_zl=int(z * 256) & 255, actor_zh=int(z))
        for name, value in values.items():
            vice.set(labels[name] + number, bytes([value]))

    def nobody():
        vice.set(0x346, b"\4")
        vice.wait_pictures(2)
        for number in range(count):
            place(number, 0.5, 0.5, actor_state=DEAD)

    def alone(kind, x, z, face, state=STAND, health=None):
        """Actor 0 as given and nobody else; the world stands still until start()."""
        nobody()
        place(0, x, z, actor_kind=kind, actor_face=face, actor_state=state,
              actor_health=health if health is not None else (25, 1)[kind], actor_react=0, actor_wait=0, actor_shoot=0,
              actor_pain=0, actor_walk=0, actor_moved=0, actor_time=0, actor_health_hi=0)

    def stand(x, z, angle=0, health=100):
        vice.pose(int(x * 256), int(z * 256), angle)
        poke(vice, "health", health)

    def start():
        vice.set(0x346, b"\0")

    def passes(pictures):
        began = vice.cycles()
        start()
        vice.wait_time(pictures, began)
        vice.set(0x346, b"\4")

    # an open run of six cells going east, nothing on it
    x, z = next((x, z) for z in range(2, 62) for x in range(2, 56)
                if all(not grid[(z + d) * 64 + x + k] for k in range(7) for d in (-1, 0, 1)))
    px, pz = x + .5, z + .5
    print(f"actors, tried in the open at row {z} from column {x}:")

    alone(0, px + 3, pz, 0)
    stand(px, pz)
    passes(40)
    expect("a guard looking away takes no notice", actor(0, "actor_state") == STAND and peek(vice, "health") == 100,
           f"state {actor(0, 'actor_state')}, health {peek(vice, 'health')}")

    alone(0, px + 5, pz, 8)
    stand(px, pz)
    vice.set(0x346, b"\4")
    vice.wait_pictures(3)
    snapshot(vice, out / "guard.png")
    passes(15)
    walked = px + 5 - (actor(0, "actor_xh") + actor(0, "actor_xl") / 256)
    expect("a guard looking this way comes", actor(0, "actor_state") == CHASE and walked > .5,
           f"state {actor(0, 'actor_state')}, {walked:.2f} tiles nearer")
    poke(vice, "health", 100)
    start()
    for _ in range(40):
        vice.wait_pictures(5)
        if peek(vice, "health") < 100:
            break
    hurt = peek(vice, "health")
    near = actor(0, "actor_xh") + actor(0, "actor_xl") / 256 - px
    expect("and shoots, stopping short of the player", hurt < 100 and near > .7, f"health {hurt}, {near:.2f} tiles off")

    alone(1, px + 1, pz, 8)
    stand(px, pz)
    start()
    for _ in range(30):
        vice.wait_pictures(5)
        if peek(vice, "health") < 100:
            break
    expect("a dog bites", peek(vice, "health") < 100, f"health {peek(vice, 'health')}")

    # what they look like, against the reference
    pictures = meta["actor_pictures"]
    worst, sheet_rows = 100.0, []
    for what, kind, off, face, values, frame in (("guard", 0, 3, 8, {}, 0), ("guard close", 0, 1.2, 8, {}, 0),
                                                 ("dog", 1, 2, 8, {}, 0), ("dog biting", 1, .9, 8, {"actor_shoot": 16}, 26),
                                                 ("dog leaping", 1, .8, 8, {"actor_shoot": 25}, 25), ("dog landing", 1, .8, 8, {"actor_shoot": 5}, 27),
                                                 ("guard firing", 0, 2, 8, {"actor_shoot": 16}, 26)):
        alone(kind, px + off, pz, face)
        for name, value in values.items():
            vice.set(labels[name], bytes([value]))
        stand(px, pz)
        vice.wait_pictures(4)
        opened = vice.get(0x740, 64)
        wanted = [column_colours(*cast(px, pz, 0, c, opened)[:2]) for c in range(40)]
        gone = gone_things(vice)
        covered = things_over(wanted, px, pz, 0, opened, gone, [(px + off, pz, pictures[kind * 32 + frame])])
        screen = cells(vice.screen())
        # a block counts if the reference has its colour there or right beside it: small figures are a block out easily
        share = 100 * sum(any(screen[c][h] == wanted[a][b] for a in (c - 1, c, c + 1) for b in (h - 1, h, h + 1) if 0 <= a < 40 and 0 <= b < 40)
                          for c, h in covered) / max(len(covered), 1)
        worst = min(worst, share)
        results.append(f"  {what} at {off}: {share:.1f}% of the {len(covered)} blocks it and the things cover as the reference")
        sheet_rows.append((screen, wanted))
    from PIL import Image
    sheet = Image.new("RGB", (660, 170 * len(sheet_rows)), (255, 0, 255))
    for row, (screen, wanted) in enumerate(sheet_rows):
        sheet.paste(picture(screen), (0, 170 * row))
        sheet.paste(picture(wanted), (340, 170 * row))
    sheet.save(out / "actors.png")
    if worst < 85:
        failures.append("the actors are drawn wrong")

    # shooting one
    alone(0, px + 2, pz, 0)
    stand(px, pz)
    poke(vice, "ammo", 50)
    poke(vice, "score", 0, 3)
    listed = peek(vice, "drops")
    vice.wait_pictures(3)
    start()
    shots = 0
    while actor(0, "actor_state") < DYING and shots < 20:
        poke(vice, "health", 100)
        tap(vice, 16, 2)
        vice.wait_pictures(3)
        shots += 1
    vice.wait_pictures(12)
    vice.set(0x346, b"\4")
    expect("shots kill a guard, for 100 points", actor(0, "actor_state") == DEAD and peek(vice, "score", 3) == 0x100,
           f"state {actor(0, 'actor_state')} after {shots} shots, score {peek(vice, 'score', 3):x}")
    expect("he drops a clip", peek(vice, "drops") == listed + 1, f"{peek(vice, 'drops') - listed} thing more")
    vice.wait_pictures(3)
    snapshot(vice, out / "guard-dead.png")
    ammo = peek(vice, "ammo")
    drop = vice.get(labels["drop_x"] + listed, 1)[0], vice.get(labels["drop_z"] + listed, 1)[0]
    stand(drop[0] + .5, drop[1] + .5)
    vice.wait_pictures(3)
    expect("the clip holds four rounds", peek(vice, "ammo") == ammo + 4, f"ammo {ammo} to {peek(vice, 'ammo')}")

    # a wall between
    wx, wz = next((x, z) for z in range(2, 62) for x in range(2, 60)
                  if not grid[z * 64 + x] and 0 < grid[z * 64 + x + 1] < 64 and not grid[z * 64 + x + 2])
    alone(0, wx + 2.5, wz + .5, 8)
    stand(wx + .5, wz + .5)
    passes(20)
    expect("no notice through a wall", actor(0, "actor_state") == STAND, f"state {actor(0, 'actor_state')}")

    # a door stays open around somebody
    number, (door_x, door_z, vertical) = next(iter(enumerate(meta["doors"])))
    alone(0, door_x + .5, door_z + .5, 0, DEAD)
    vice.set(labels["actor_state"], bytes([STAND]))
    vice.set(labels["actor_face"], bytes([0 if vertical else 4]))
    stand(px, pz)
    vice.set(0x740 + number, b"\xff")
    vice.set(0x700 + number, b"\2")
    vice.set(0x780 + number, b"\x0a")
    passes(60)
    held = vice.get(0x740 + number, 1)[0]
    place(0, .5, .5, actor_state=DEAD)
    passes(60)
    expect("a door waits for whoever stands in it", held == 255 and vice.get(0x740 + number, 1)[0] == 0,
           f"{held}/255 open with a guard in it, {vice.get(0x740 + number, 1)[0]}/255 without")

    # nobody can push a wall onto somebody
    stand_at, (sx, sz), (dx, dz) = secret_places()[0]
    if not peek(vice, "push_on") and vice.get(labels["map"] + sz * 64 + sx, 1)[0]:
        alone(0, sx + dx + .5, sz + dz + .5, 0, DEAD)
        vice.set(labels["actor_state"], bytes([STAND]))
        vice.pose(*stand_at)
        start()
        vice.wait_pictures(2)
        tap(vice, 16, 3)
        expect("a secret wall with somebody behind it stays", not peek(vice, "push_on"), f"moving {peek(vice, 'push_on')}")

    # dying, and starting over
    alone(1, px + .9, pz, 8)
    stand(px, pz, health=1)
    lives = peek(vice, "lives")
    start()
    for _ in range(60):
        vice.wait_pictures(2)
        if not peek(vice, "health"):
            break
    expect("the player can die", not peek(vice, "health"), f"health {peek(vice, 'health')}")
    snapshot(vice, out / "dead.png")
    for _ in range(80):
        vice.wait_pictures(3)
        if peek(vice, "health"):
            break
    # the floor is loaded again from the cartridge, with the screen dark
    for _ in range(300):
        if vice.get(0xd011, 1)[0] & 0x10:
            break
        vice.go(0.1)
    vice.set(0x346, b"\4")
    now = (peek(vice, "lives"), peek(vice, "health"), peek(vice, "ammo"), tuple(struct.unpack("<HHH", vice.get(0x340, 6))))
    expect("the floor starts again, a life the less", now == (lives - 1, 100, 8, tuple(meta["start"])),
           f"lives {lives} to {now[0]}, health {now[1]}, ammo {now[2]}, at {now[3]}")
    # (one that can see the start may have noticed the player again already)
    back = sum(actor(i, "actor_state") <= CHASE and actor(i, "actor_health") in (25, 1) for i in range(count))
    expect("and everybody is back", back == count, f"{back} of {count}")

    if vice.reu:
        expect("the REU still has the floor", peek(vice, "reu_holds") == 1, f"holds {peek(vice, 'reu_holds') - 1}")

    # and things are still drawn, in both screen memories (the first of several restarts once broke this)
    vice.pose(*meta["start"][:2], 0)
    covered = []
    for again in range(2):
        poke(vice, "health", 0)
        poke(vice, "dying", 1)
        vice.set(0x346, b"\0")
        vice.wait_pictures(4)
        vice.set(0x346, b"\4")
        for turn in range(2):
            vice.set(0x346, b"\5")       # paint every column
            vice.wait_pictures(3 + turn)
            with_things = cells(vice.screen())
            vice.set(0x346, b"\x15")
            vice.wait_pictures(3)
            bare = cells(vice.screen())
            covered.append(sum(a != b for c, d in zip(with_things, bare) for a, b in zip(c, d)))
    expect("things are drawn after a restart", min(covered) > 0, f"{covered} blocks of them")

    # the rounds they walk
    where = lambda: [(vice.word(labels["actor_xl"] + i, 1), vice.word(labels["actor_xh"] + i, 1),
                      vice.word(labels["actor_zl"] + i, 1), vice.word(labels["actor_zh"] + i, 1)) for i in range(count)]
    walkers = [i for i, a in enumerate(meta["actors"]) if a[4]]
    vice.pose(128, 128, 0)      # the player in a corner of the map, inside the walls: nobody can notice
    before = where()
    passes(30)
    after = where()
    moved = sum(before[i] != after[i] for i in walkers)
    still = sum(before[i] == after[i] for i in range(count) if i not in walkers)
    expect("patrols walk, the others stand", moved >= len(walkers) - 1 and still >= count - len(walkers) - 1,
           f"{moved} of {len(walkers)} patrols moved, {still} of {count - len(walkers)} others stood")
    print("\n".join(results))


def check_reu(vice, failures):
    """In every region of the floor: the textures and tables the REU gave are the ones the converter chose."""
    wrong, seen, sets = [], 0, set()
    for region in range(64):
        cell = next(((x, z) for z in range(region // 8 * 8, region // 8 * 8 + 8) for x in range(region % 8 * 8, region % 8 * 8 + 8)
                     if not grid[z * 64 + x]), None)
        if cell is None:
            continue
        vice.pose(cell[0] * 256 + 128, cell[1] * 256 + 128, 0)
        vice.wait_pictures(3)
        number = meta["region_set"][region]
        pages, slot = meta["set_pages"][number], meta["set_slot"][number]
        lower = vice.get(0x9000, 4096)
        upper = vice.get(0x8000, 4096)
        expected = bytearray(4096)
        for place, page in enumerate(pages):
            for i, colour in enumerate(meta["page_colours"][page]):
                expected[i // 16 * 256 + place * 16 + i % 16] = colour
        tables = vice.get(labels["wall_ns"], 192)
        wanted = bytes(slot[p] * 16 for name in ("page_ns", "page_ew", "page_door") for p in meta[name])
        seen += 1
        sets.add(number)
        if lower != bytes(expected) or upper != bytes(c << 4 for c in expected) or tables != wanted:
            wrong.append(region)
    print(f"REU: {seen} regions walked through, {len(sets)} different sets of textures, wrong in {len(wrong)}")
    if wrong:
        failures.append(f"REU: the textures of regions {wrong} are not as chosen")


S_TITLE, S_MENU, S_EPISODE, S_SKILL, S_OPTIONS, S_CONTROLS, S_SCORES, S_TALLY, S_SECRET, S_VICTORY, S_LOAD, S_SAVE = range(12)


def until(vice, done, limit=10):
    end = time.time() + limit
    while not done():
        if time.time() > end:
            return False
        vice.go(0.02)
    return True


def push(vice, value):
    """The stick or the button in a menu: menus draw no pictures to count by."""
    vice.joystick(value)
    vice.go(0.05)
    vice.joystick(0)
    vice.go(0.05)


def on_screen(vice, number):
    return peek(vice, "in_front") == 1 and peek(vice, "which_screen") == number and vice.get(0xd011, 1)[0] & 0x10 != 0


def go_to(vice, value, done, tries=5):
    """Pushes until done(): a push that the program did not see is made again."""
    for _ in range(tries):
        push(vice, value)
        if until(vice, done, 3):
            return True
    return False


def choose(vice, line):
    """Down the list to this line, and fire is left to the caller."""
    for _ in range(12):
        if peek(vice, "pick") == line:
            return True
        push(vice, 2)
    return False


def start_game(vice, failures, skill=2, out=None):
    """From the title or a menu into floor 1 at this difficulty, the way a player gets there."""
    def shot(name):
        if out:
            vice.go(0.1)
            snapshot_screen(vice, out / f"menu-{name}.png")

    good = until(vice, lambda: peek(vice, "in_front") == 1 and vice.get(0xd011, 1)[0] & 0x10, 60)
    if good and peek(vice, "which_screen") == S_TITLE:
        until(vice, lambda: on_screen(vice, S_TITLE))
        shot("title")
        good = go_to(vice, 16, lambda: on_screen(vice, S_MENU))
    if good:
        shot("main")
        good = choose(vice, 0) and go_to(vice, 16, lambda: on_screen(vice, S_EPISODE))
    if good:
        shot("episode")
        good = go_to(vice, 16, lambda: on_screen(vice, S_SKILL))
    if good:
        for _ in range(8):
            if peek(vice, "pick") != skill:
                push(vice, 2)
        shot("skill")
        good = go_to(vice, 16, lambda: peek(vice, "in_front") == 0)
    if not good:
        failures.append(f"the menus do not lead into a game (screen {peek(vice, 'which_screen')})")
        return False
    return arrive(vice, 0, failures, "a new game")


def check_boot(vice, failures, out=None):
    """The cartridge has started the program; the title, and from it floor 1."""
    use_floor(0)
    if not until(vice, lambda: peek(vice, "in_front") == 1 and peek(vice, "which_screen") == S_TITLE, 60):
        failures.append("the cartridge does not come to the title")
        return False
    if not start_game(vice, failures, out=out):
        return False
    loaded = vice.get(labels["map"], 4096)
    print(f"cartridge boot: floor {peek(vice, 'floor') + 1} loaded, map {'as converted' if loaded == grid else 'DIFFERENT'}, "
          f"player at {struct.unpack('<HHH', vice.get(0x340, 6))}")
    if loaded != grid or tuple(struct.unpack("<HHH", vice.get(0x340, 6))) != tuple(meta["start"]):
        failures.append("floor 1 is not as converted after the boot")
    return True


def use_floor(number):
    """The reference's data becomes that floor's."""
    global meta, grid, texture, table, wall_ns, wall_ew, door_tex, door_vert
    stem = build / "floors" / f"{number:02}"
    meta = json.loads(stem.with_suffix(".json").read_text())
    grid = stem.with_suffix(".map").read_bytes()
    texture = stem.with_suffix(".tex").read_bytes()
    table = stem.with_suffix(".meta").read_bytes()
    wall_ns, wall_ew, door_tex, door_vert = (table[i:i + 64] for i in range(0, 256, 64))


def switch_places():
    """For each elevator switch with an open tile west or east of it: (where to stand, the angle, the cell)."""
    places = []
    for at, cell in enumerate(grid):
        if cell != meta["switch"]:
            continue
        x, z = at % 64, at // 64
        for side, angle in ((-1, 0), (1, 512)):
            if not grid[z * 64 + x + side]:
                places.append(((x + side) * 256 + 128, z * 256 + 128, angle, (x, z)))
    return places


def arrive(vice, number, failures, what):
    """Waits for floor `number` to be there and checks it against the converter's data."""
    end = time.time() + 60
    while not (peek(vice, "floor") == number and not peek(vice, "leaving") and not peek(vice, "in_front")
               and vice.get(0xd011, 1)[0] & 0x10):
        if time.time() > end:
            failures.append(f"{what}: floor {number} does not come")
            return False
        if peek(vice, "in_front") and vice.get(0xd011, 1)[0] & 0x10:
            push(vice, 16)      # the statistics between floors
        vice.go(0.1)
    use_floor(number)
    vice.wait_pictures(3)
    return True


def walls_agree(vice, poses):
    """The share of blocks that are as the reference, over these places."""
    same = 0
    for x, z, angle in poses:
        vice.pose(x, z, angle)
        vice.wait_pictures(3)
        opened = vice.get(0x740, 64)
        screen = cells(vice.screen())
        wanted = [column_colours(*cast(x / 256, z / 256, angle, c, opened)[:2]) for c in range(40)]
        same += sum(a == b for c in range(40) for a, b in zip(screen[c], wanted[c]))
    return same / (16 * len(poses))


def check_floors(vice, out, failures):
    """The elevator: from floor 1 to the next with what the player carries, and a late floor."""
    vice.hidden = 16 | 32
    vice.set(0x346, b"\0")
    x, z, angle, cell = switch_places()[0]
    following, there = meta["next"], meta["pressed"]
    vice.pose(x, z, angle)
    poke(vice, "health", 77)
    poke(vice, "ammo", 33)
    poke(vice, "weapon", 2)
    poke(vice, "score", 0x1234, 3)
    lives = peek(vice, "lives")
    poke(vice, "play_secs", 40, 2)
    poke(vice, "got_treasure", 0)
    par = peek(vice, "lv_par", 2)
    vice.wait_pictures(3)
    vice.joystick(16)
    for _ in range(100):
        vice.go(0.02)
        if peek(vice, "leaving"):
            break
    vice.joystick(0)
    pressed = vice.get(labels["map"] + cell[1] * 64 + cell[0], 1)[0]
    seconds, bonus = None, None
    if until(vice, lambda: on_screen(vice, S_TALLY), 30):
        seconds = peek(vice, "play_secs", 2)
        vice.go(2)
        bonus = int(f"{peek(vice, 'bonus', 2):x}") * 100
        snapshot_screen(vice, out / "statistics.png")
    wanted_bonus = None if seconds is None else max(par - seconds, 0) * 500
    print(f"statistics: {seconds} s against a par of {par} s, bonus {bonus}")
    if seconds is None or bonus != wanted_bonus:
        failures.append(f"the statistics between floors are wrong: bonus {bonus}, not {wanted_bonus}")
    if not arrive(vice, following, failures, "the elevator"):
        return
    carried = (peek(vice, "health"), peek(vice, "ammo"), peek(vice, "weapon"), peek(vice, "score", 3), peek(vice, "lives"))
    start = tuple(struct.unpack("<HHH", vice.get(0x340, 6)))
    loaded = vice.get(labels["map"], 4096) == grid
    share = walls_agree(vice, [tuple(meta["start"])] + open_places(8))
    print(f"elevator: switch {'pressed' if pressed == there else 'NOT pressed'}, on to floor {following + 1}; health, ammo, "
          f"weapon, score, lives {carried}; keys {peek(vice, 'keys')}; map {'as converted' if loaded else 'DIFFERENT'}; "
          f"walls {share:.1f}% as the reference")
    points = int(str(1234 + (bonus or 0)), 16)
    if pressed != there or carried != (77, 33, 2, points, lives) or start != tuple(meta["start"]) or not loaded or share < 90:
        failures.append("the floor change is wrong")

    # a late floor, by way of the same countdown the elevator starts
    late = 57
    if not load(vice, late, failures, "a late floor"):
        return
    loaded = vice.get(labels["map"], 4096) == grid
    vice.hidden = 16 | 32
    vice.set(0x346, b"\0")
    share = walls_agree(vice, [tuple(meta["start"])] + open_places(8))
    vice.hidden = 0
    vice.set(0x346, b"\0")
    vice.pose(*meta["start"])
    vice.wait_pictures(20)
    snapshot(vice, out / "late-floor.png")
    number = bar_number(vice, 1, 3)
    print(f"late floor {late + 1} ({meta['floor']}): map {'as converted' if loaded else 'DIFFERENT'}, walls {share:.1f}% "
          f"as the reference, {peek(vice, 'actors')} actors (converted: {len(meta['actors'])}), bar says floor {number}")
    if not loaded or share < 85 or peek(vice, "actors") != len(meta["actors"]) or number != str(meta["number"]):
        failures.append("the late floor is wrong")
    if vice.reu:
        vice.hidden = 16 | 32       # or the player is shot on the way, and the floor loaded afresh
        vice.set(0x346, b"\0")
        check_reu(vice, failures)
        vice.hidden = 0
    use_floor(0)


def load(vice, number, failures, what):
    """Has the program load floor `number`, as the elevator would."""
    poke(vice, "health", 100)          # or a death on the way would load the floor died on instead
    # the floor said to be left is one of the same episode, or this would be the end of one
    poke(vice, "floor", number - number % 10 + (number % 10 == 0))
    poke(vice, "going_to", number)
    poke(vice, "leaving", 1)
    vice.set(0x346, bytes([0]))
    return arrive(vice, number, failures, what)


def press(vice, pictures=3):
    """Fire, pressed once. It opens, pushes and throws the switch when nobody is in the sights."""
    vice.joystick(16)
    vice.wait_pictures(pictures)
    vice.joystick(0)
    vice.wait_pictures(2)


def check_features(vice, out, failures):
    """What floor 1 has none of: locked doors and keys, the chain gun, the secret elevator, the bosses."""
    results = []

    def expect(what, good, got):
        results.append(f"  {what}: {got}{'' if good else '   WRONG'}")
        if not good:
            failures.append(f"features: {what}")

    # keys, a locked door and the chain gun, on floor 2
    vice.hidden = 16 | 32
    if not load(vice, 1, failures, "floor 2"):
        return
    number, (door_x, door_z, vertical), way = next(
        (i, d, way) for i, d in enumerate(meta["doors"]) if meta["locks"][i] for way in (1, -1)
        if not grid[(d[1] - way * (not d[2])) * 64 + d[0] - way * d[2]])
    lock = meta["locks"][number]
    if vertical:
        vice.pose(door_x * 256 + 128 - way * 288, door_z * 256 + 128, 0 if way > 0 else 512)
    else:
        vice.pose(door_x * 256 + 128, door_z * 256 + 128 - way * 288, 256 if way > 0 else 768)
    vice.wait_pictures(3)
    press(vice)
    vice.wait_pictures(20)
    shut = vice.get(0x740 + number, 1)[0]
    at = next(t for t in meta["things"] if t[3] == 11 + lock)
    before = vice.get(0x340, 6)
    vice.pose(at[0] * 256 + 128, at[1] * 256 + 128, 0)
    vice.wait_pictures(3)
    held = peek(vice, "keys")
    vice.set(0x340, before)
    vice.wait_pictures(3)
    press(vice)
    vice.wait_pictures(20)
    opened = vice.get(0x740 + number, 1)[0]
    expect("a locked door stays shut without its key, and opens with it", shut == 0 and held == lock and opened > 200,
           f"{shut}/255 open without, keys {held} after stepping on the key, {opened}/255 with it")
    gun = next(t for t in meta["things"] if t[3] == 15)
    poke(vice, "ammo", 40)
    poke(vice, "weapon", 1)
    vice.pose(gun[0] * 256 + 128, gun[1] * 256 + 128, 0)
    vice.wait_pictures(3)
    weapon, ammo = peek(vice, "weapon"), peek(vice, "ammo")
    vice.pose(*meta["start"])
    vice.wait_pictures(5)
    snapshot(vice, out / "chaingun-and-key.png")
    vice.joystick(16)
    vice.wait_time(20)
    vice.joystick(0)
    vice.wait_pictures(3)
    expect("the chain gun is picked up and keeps firing", weapon == 3 and ammo == 46 and peek(vice, "ammo") < 40,
           f"weapon {weapon}, ammo {ammo}, after two seconds of fire {peek(vice, 'ammo')}")

    # the secret elevator, on floor 1
    load(vice, 0, failures, "floor 1")
    secret = meta["secret_next"]
    x, z, angle, cell = next(p for p in switch_places() if [p[0] >> 8, p[1] >> 8] in meta["alternate"])
    vice.pose(x, z, angle)
    vice.wait_pictures(3)
    press(vice, 1)
    there = arrive(vice, secret, failures, "the secret elevator")
    expect("the secret elevator leads to the secret floor", there, f"floor {peek(vice, 'floor') + 1}")

    # a boss with a second shape, on floor 29: shot, it becomes the other; that one shot, the episode is over
    vice.hidden = 0
    if not load(vice, 28, failures, "floor 29"):
        return
    kinds = vice.get(labels["actor_kind"], len(meta["actors"]))
    boss = next(i for i, k in enumerate(kinds) if meta["kinds"][12 * 8 + k] != 255)
    following = meta["next"]
    x, z = next((x, z) for z in range(2, 62) for x in range(2, 56)
                if all(not grid[(z + d) * 64 + x + k] for k in range(5) for d in (-1, 0, 1)))

    def shoot(number):
        for _ in range(30):
            if vice.get(labels["actor_state"] + number, 1)[0] >= DYING:
                return True
            poke(vice, "health", 100)
            poke(vice, "ammo", 90)
            for name, value in (("actor_xl", 128), ("actor_xh", x + 3), ("actor_zl", 128), ("actor_zh", z),
                                ("actor_health", 1), ("actor_health_hi", 0)):
                vice.set(labels[name] + number, bytes([value]))
            vice.pose(x * 256 + 128, z * 256 + 128, 0)
            tap(vice, 16, 2)
        return False

    count = peek(vice, "actors")
    first = shoot(boss)
    vice.wait_pictures(15)
    more = peek(vice, "actors")
    poke(vice, "score", 0x020000, 3)
    second = shoot(count) if more > count else False
    won = until(vice, lambda: on_screen(vice, S_VICTORY), 30)
    if won:
        vice.go(0.5)
        snapshot_screen(vice, out / "menu-victory.png")
    scores = won and go_to(vice, 16, lambda: on_screen(vice, S_SCORES))
    vice.go(0.3)
    if scores:
        snapshot_screen(vice, out / "menu-scores.png")
    title = scores and go_to(vice, 16, lambda: on_screen(vice, S_TITLE))
    expect("the boss changes shape, and its death ends the episode: the score, a name, the title",
           bool(first and second and more == count + 1 and title),
           f"actors {count} to {more}, won {won}, scores {scores}, title {title}")
    table = vice.get(labels["table"], 7 * 12)
    scored = [int(f"{int.from_bytes(table[i + 8:i + 11], 'little'):x}") for i in range(0, len(table), 12)]
    expect("the score is in the table, in its order", any(20000 <= s < 30000 for s in scored) and scored == sorted(scored, reverse=True),
           scored)
    print("features:\n" + "\n".join(results))
    if title:
        start_game(vice, failures)


FLY, GONE, GHOST = 5, 6, 7


def check_gameplay(vice, out, failures):
    """The knife and the keys for the weapons, what bosses throw and how they back away, floor 30's ghosts, and a
    patrol far off coming to a door."""
    results = []

    def expect(what, good, got):
        results.append(f"  {what}: {got}{'' if good else '   WRONG'}")
        if not good:
            failures.append(f"gameplay: {what}")

    def actor(number, name):
        return vice.get(labels[name] + number, 1)[0]

    def place(number, x, z, **values):
        values.update(actor_xl=int(x * 256) & 255, actor_xh=int(x), actor_zl=int(z * 256) & 255, actor_zh=int(z))
        for name, value in values.items():
            vice.set(labels[name] + number, bytes([value]))

    def frozen():
        vice.set(0x346, b"\4")
        vice.wait_pictures(2)

    def nobody_but(number=None):
        """The world stands still, and everybody else lies dead in a corner."""
        frozen()
        for other in range(peek(vice, "actors")):
            if other != number:
                place(other, 0.5, 0.5, actor_state=DEAD)

    def open_run():
        for length, wide in ((9, 1), (7, 1), (7, 0)):     # the widest and longest there is
            for z in range(2, 62):
                for x in range(2, 63 - length):
                    if all(not grid[(z + d) * 64 + x + k] for k in range(length) for d in range(-wide, wide + 1)):
                        return x, z
        raise AssertionError("no open run on this floor")

    def fresh(number, x, z, state, health, face=8):
        place(number, x, z, actor_face=face, actor_state=state, actor_health=health & 255, actor_health_hi=health >> 8,
              actor_react=0, actor_wait=0, actor_shoot=0, actor_pain=0, actor_walk=0, actor_moved=0, actor_time=0)

    def where(number):
        return (actor(number, "actor_xh") + actor(number, "actor_xl") / 256,
                actor(number, "actor_zh") + actor(number, "actor_zl") / 256)

    # --- the knife and the keys, floor 1 -----------------------------------------------------------
    vice.hidden = 0
    if not load(vice, 0, failures, "floor 1"):
        return
    x, z = open_run()
    px, pz = x + .5, z + .5
    def running(value=0):
        vice.set(0x346, bytes([value]))
        vice.wait_pictures(2)

    def held(x):
        """A guard who has noticed the player and takes an age to do anything about it."""
        frozen()
        fresh(0, x, pz, CHASE, 25)
        vice.set(labels["actor_react"], b"\xff")
        running()

    nobody_but(0)
    vice.pose(int(px * 256), int(pz * 256), 0)
    held(px + 3)
    poke(vice, "weapon", 1)
    poke(vice, "ammo", 0)
    tap(vice, 16)                       # the empty pistol gives way to the knife
    drawn = peek(vice, "weapon")
    frozen()                            # half a second of waiting is many of the game's
    vice.go(0.5)
    snapshot_screen(vice, out / "knife.png")
    running()
    for _ in range(3):
        vice.set(labels["actor_react"], b"\xff")   # it goes by the clock: five seconds of it
        tap(vice, 16, 4)
        vice.wait_time(6)
    far = actor(0, "actor_health")
    held(px + 1.1)
    for _ in range(8):
        vice.set(labels["actor_react"], b"\xff")
        tap(vice, 16, 4)
        vice.wait_time(6)
        if actor(0, "actor_state") >= DYING:
            break
    expect("without rounds the knife comes out, and cuts only what is near", drawn == 0 and far == 25
           and (actor(0, "actor_state") >= DYING or actor(0, "actor_health") < 25) and peek(vice, "ammo") == 0,
           f"weapon {drawn}, health at three tiles {far}, at one {actor(0, 'actor_health')}, state {actor(0, 'actor_state')}")
    nobody_but()
    running(8)                          # the chips' readings made up: numkey is ours
    clip = next(t for t in meta["things"] if t[3] in (4, 5))
    before = vice.get(0x340, 6)
    vice.pose(clip[0] * 256 + 128, clip[1] * 256 + 128, 0)
    vice.wait_pictures(3)
    back = (peek(vice, "weapon"), peek(vice, "ammo"))
    vice.set(0x340, before)
    poke(vice, "arsenal", 3)
    taken = []
    for key in (1, 2, 4, 3):
        poke(vice, "numkey", key)
        vice.wait_pictures(3)
        taken.append(peek(vice, "weapon"))
    poke(vice, "arsenal", 1)
    poke(vice, "numkey", 3)
    vice.wait_pictures(3)
    taken.append(peek(vice, "weapon"))
    poke(vice, "numkey", 0)
    expect("picked up rounds bring the pistol back; the keys take what the player has, and no more",
           back[0] == 1 and back[1] > 0 and taken == [0, 1, 3, 2, 2], f"after the clip {back}, keys 1 2 4 3 3 give {taken}")
    vice.set(0x346, b"\4")
    vice.wait_pictures(2)
    poke(vice, "numkey", 3)
    vice.set(0x346, b"\0")
    vice.wait_pictures(3)
    expect("no key is read where none is down", peek(vice, "numkey") == 0, peek(vice, "numkey"))

    # --- Schabbs backs away, and what they throw flies ---------------------------------------------
    if not load(vice, 18, failures, "floor 19"):
        return
    kinds = vice.get(labels["actor_kind"], len(meta["actors"]))
    boss = next(i for i, k in enumerate(kinds) if meta["kinds"][4 * 8 + k] == 3)
    x, z = open_run()
    px, pz = x + .5, z + .5
    nobody_but(boss)
    fresh(boss, px + 2, pz, CHASE, 2000)
    vice.set(labels["actor_wait"] + boss, b"\xff")
    vice.pose(int(px * 256), int(pz * 256), 0)
    poke(vice, "health", 100)
    began = vice.cycles()
    vice.set(0x346, b"\0")
    vice.wait_time(8, began)
    frozen()
    off = where(boss)[0] - px
    expect("a boss that throws backs away from one who is near", off > 2.4, f"2.00 tiles became {off:.2f}")
    fresh(boss, px + 6, pz, CHASE, 2000)
    vice.set(0x346, b"\0")
    flying = until(vice, lambda: FLY in vice.get(labels["actor_state"], peek(vice, "actors")), 20)
    number = vice.get(labels["actor_state"], peek(vice, "actors")).find(bytes([FLY]))
    if flying:
        frozen()
        place(number, px + 2.5, pz)
        vice.wait_pictures(3)
        snapshot(vice, out / "needle.png")
        vice.set(labels["actor_wait"] + boss, b"\xff")
        vice.set(0x346, b"\0")
    struck = flying and until(vice, lambda: peek(vice, "health") < 100, 20)
    harm = 100 - peek(vice, "health")
    expect("what is thrown flies, and hurts when it arrives", bool(struck) and 5 <= harm <= 60 and actor(number, "actor_state") == GONE,
           f"thrown {flying}, harm {harm}, then state {actor(number, 'actor_state') if flying else None}")
    # one thrown past the player ends at a wall
    vice.set(labels["actor_wait"] + boss, b"\xff")
    poke(vice, "health", 100)
    if flying:
        frozen()
        place(number, px + 2, pz, actor_state=FLY)
        vice.set(labels["actor_react"] + number, bytes([0]))
        vice.set(labels["actor_wait"] + number, bytes([256 - 40]))
        vice.set(0x346, b"\0")
        ended = until(vice, lambda: actor(number, "actor_state") == GONE, 20)
        expect("one that misses ends at a wall", ended and peek(vice, "health") == 100, f"gone {ended}, health {peek(vice, 'health')}")

    # --- floor 30's ghosts -------------------------------------------------------------------------
    if not load(vice, 29, failures, "floor 30"):
        return
    states = vice.get(labels["actor_state"], peek(vice, "actors"))
    ghosts = [i for i, state in enumerate(states) if state == GHOST]
    expect("floor 30 has its four ghosts", len(ghosts) == 4, len(ghosts))
    if ghosts:
        ghost = ghosts[0]
        x, z = open_run()
        px, pz = x + .5, z + .5
        nobody_but(ghost)
        place(ghost, px + 3, pz)
        vice.pose(int(px * 256), int(pz * 256), 0)
        vice.wait_pictures(3)
        snapshot(vice, out / "ghost.png")
        poke(vice, "weapon", 1)
        poke(vice, "ammo", 90)
        for _ in range(4):
            tap(vice, 16)
        unharmed = actor(ghost, "actor_state") == GHOST
        poke(vice, "health", 100)
        vice.set(0x346, b"\0")
        touched = until(vice, lambda: peek(vice, "health") < 100, 20)
        off = where(ghost)[0] - px
        expect("a ghost cannot be shot, comes, and hurts what it touches", unharmed and touched and off < 1.2,
               f"still there {unharmed}, {off:.2f} tiles off, health {peek(vice, 'health')}")

    # --- a patrol far off comes to a door ----------------------------------------------------------
    if not load(vice, 0, failures, "floor 1"):
        return
    number, (door_x, door_z, vertical) = next(
        (i, d) for i, d in enumerate(meta["doors"]) if d[2] and not meta["locks"][i]
        and not grid[d[1] * 64 + d[0] - 1] and max(abs(d[0] - (meta["start"][0] >> 8)), abs(d[1] - (meta["start"][1] >> 8))) > 12)
    nobody_but(0)
    fresh(0, door_x - .5, door_z + .5, PATROL, 25, face=0)
    vice.set(0x740 + number, b"\0")
    vice.set(0x700 + number, b"\0")
    vice.pose(*meta["start"])
    vice.set(0x346, b"\0")
    opened = until(vice, lambda: vice.get(0x740 + number, 1)[0] > 0, 20)
    through = opened and until(vice, lambda: where(0)[0] > door_x + .5, 20)
    expect("a patrol far off opens the door in its way, and goes through", bool(through), f"opened {opened}, at {where(0)[0]:.2f}, door at {door_x}")

    print("gameplay:\n" + "\n".join(results))
    vice.hidden = 16 | 32
    vice.set(0x346, b"\0")
    load(vice, 0, failures, "floor 1")


def check_all_floors(vice, failures):
    """Every floor: it loads, its map, things and actors are as converted, its walls are drawn, and it runs."""
    wrong, shares = [], []
    for number in range(60):
        vice.hidden = 16 | 32
        if not load(vice, number, failures, "all floors"):
            return
        good = vice.get(labels["map"], 4096) == grid and peek(vice, "actors") == len(meta["actors"])
        share = walls_agree(vice, [tuple(meta["start"])] + open_places(2))
        shares.append(share)
        vice.hidden = 0
        vice.set(0x346, bytes([2]))
        began = vice.word(0x348)
        vice.go(0.1)
        vice.wait_pictures(5)
        if not good or share < 80 or vice.word(0x348) == began:
            wrong.append(number + 1)
    print(f"all floors: 60 loaded; walls {min(shares):.1f}% to {max(shares):.1f}% as the reference; wrong: {wrong or 'none'}")
    if wrong:
        failures.append(f"floors {wrong} are wrong")


def check_front(vice, out, failures):
    """The menus in the middle of a game, and what is chosen there."""
    results = []

    def expect(what, good, got):
        results.append(f"  {what}: {got}{'' if good else '   WRONG'}")
        if not good:
            failures.append(f"menus: {what}")

    vice.hidden = 32
    vice.set(0x346, b"\0")
    vice.pose(*meta["start"])
    vice.wait_pictures(5)
    # both mouse buttons
    vice.set(0x346, b"\x08")
    poke(vice, "fake_potx", 64)
    poke(vice, "fake_poty", 64)
    poke(vice, "fake_buttons", 0x11)
    opened = until(vice, lambda: on_screen(vice, S_MENU), 20)
    poke(vice, "fake_buttons", 0)
    vice.go(0.1)
    expect("both mouse buttons stop the game at the menu", opened and peek(vice, "pick") == 7,
           f"menu {opened}, standing at line {peek(vice, 'pick')}")
    snapshot_screen(vice, out / "menu-ingame.png")
    vice.set(0x346, b"\0")    # the step back to the real counters moves the choice, as the mouse would
    vice.go(0.1)
    choose(vice, 1)
    expect("the options", go_to(vice, 16, lambda: on_screen(vice, S_OPTIONS)), peek(vice, "which_screen"))
    vice.go(0.2)
    snapshot_screen(vice, out / "menu-options.png")
    choose(vice, 0)
    go_to(vice, 16, lambda: peek(vice, "fx_on") == 0)
    choose(vice, 1)
    go_to(vice, 16, lambda: peek(vice, "tunes_on") == 0)
    vice.go(0.2)
    quiet = [vice.get(0xd400 + voice * 7 + 4, 1)[0] & 1 for voice in range(3)]
    expect("effects and music are switched off", peek(vice, "fx_on") == 0 and peek(vice, "tunes_on") == 0 and not any(quiet),
           f"effects {peek(vice, 'fx_on')}, music {peek(vice, 'tunes_on')}, gates {quiet}")
    go_to(vice, 16, lambda: peek(vice, "tunes_on") == 1)
    choose(vice, 0)
    go_to(vice, 16, lambda: peek(vice, "fx_on") == 1)
    choose(vice, 2)
    go_to(vice, 16, lambda: on_screen(vice, S_MENU))
    choose(vice, 2)
    expect("the controls", go_to(vice, 16, lambda: on_screen(vice, S_CONTROLS)), peek(vice, "which_screen"))
    vice.go(0.2)
    snapshot_screen(vice, out / "menu-controls.png")
    go_to(vice, 16, lambda: on_screen(vice, S_MENU))
    choose(vice, 7)
    resumed = go_to(vice, 16, lambda: peek(vice, "in_front") == 0)
    vice.wait_pictures(6)
    share = walls_agree(vice, [tuple(meta["start"])] + open_places(4))
    vice.pose(*meta["start"])
    vice.wait_pictures(5)
    bar = bar_number(vice, 21, 3)
    snapshot(vice, out / "resumed.png")
    expect("the game goes on as it was", resumed and share > 90 and bar == str(peek(vice, "health")),
           f"walls {share:.1f}% as the reference, bar says {bar} health")
    # fire held with nobody in the sights
    vice.joystick(16)
    held = until(vice, lambda: peek(vice, "in_front") == 1, 30)
    vice.joystick(0)
    expect("fire held for three seconds stops the game too", held, held)
    until(vice, lambda: on_screen(vice, S_MENU))
    # the game is ended, with a score that goes into the table
    poke(vice, "score", 0x030000, 3)
    choose(vice, 6)
    push(vice, 16)
    vice.go(0.2)
    scores = go_to(vice, 16, lambda: on_screen(vice, S_SCORES))
    vice.go(0.2)
    push(vice, 1)           # the first letter, on from A to B
    push(vice, 8)           # and on to the next
    vice.go(0.2)
    snapshot_screen(vice, out / "menu-name.png")
    title = go_to(vice, 16, lambda: on_screen(vice, S_TITLE))
    name = vice.get(labels["table"], 8).decode("ascii", "replace")
    expect("an ended game's score gets a name", scores and title and name.startswith("B"), f"{name!r}, then the title {title}")
    # the easiest difficulty
    expect("a game at the easiest", start_game(vice, failures, skill=0) and peek(vice, "skill") == 0,
           f"skill {peek(vice, 'skill')}, {peek(vice, 'actors')} actors (hard: {len(meta['actors'])})")
    easy = peek(vice, "actors")
    if easy > len(meta["actors"]):
        failures.append("menus: the easiest has more actors")
    # the last life
    vice.hidden = 32
    vice.set(0x346, b"\0")
    poke(vice, "lives", 0)
    poke(vice, "score", 0, 3)
    poke(vice, "health", 0)
    poke(vice, "dying", 1)
    over = until(vice, lambda: on_screen(vice, S_SCORES), 30)
    title = over and go_to(vice, 16, lambda: on_screen(vice, S_TITLE))
    expect("after the last life: the scores, then the title", bool(title), f"scores {over}, title {title}")
    start_game(vice, failures)
    print("menus:\n" + "\n".join(results))
    vice.hidden = 0


def open_menu(vice):
    """Both buttons of the made-up mouse."""
    flags = vice.get(0x346, 1)[0]
    vice.set(0x346, bytes([flags | 8]))
    poke(vice, "fake_potx", 64)
    poke(vice, "fake_poty", 64)
    poke(vice, "fake_buttons", 0x11)
    opened = until(vice, lambda: on_screen(vice, S_MENU), 20)
    poke(vice, "fake_buttons", 0)
    vice.go(0.1)
    vice.set(0x346, bytes([flags]))
    vice.go(0.1)
    return opened


def saved_state(vice):
    """Everything a saved game is to bring back, by name."""
    def span(first, last):
        return vice.get(labels[first], labels[last] + 1 - labels[first])
    return {"place and view": vice.get(0x340, 6), "health to score": vice.get(labels["health"], 7), "keys": vice.get(labels["keys"], 1),
            "doors": vice.get(0x700, 192), "the moving wall": span("push_on", "push_num"),
            "things taken and dropped": span("taken", "changed"), "actors": vice.get(labels["actor_xl"], 1536),
            "how many actors": vice.get(labels["actors"], 2), "map": vice.get(labels["map"], 4096),
            "floor": vice.get(labels["floor"], 1), "difficulty": vice.get(labels["skill"], 1)}


def menu_line(vice, line, screen):
    """From the main menu: that line, and fire until that screen is there."""
    return choose(vice, line) and go_to(vice, 16, lambda: on_screen(vice, screen))


def check_disk(vice, out, failures):
    """A game saved, spoilt and loaded again."""
    vice.hidden = 0
    vice.set(0x346, b"\4")
    vice.pose(meta["start"][0] + 60, meta["start"][1], 100)
    for name, value in (("health", 55), ("ammo", 33), ("lives", 2), ("weapon", 2), ("keys", 1)):
        poke(vice, name, value)
    poke(vice, "score", 0x012300, 3)
    vice.set(0x701, b"\2")        # a door open
    vice.set(0x741, b"\xff")
    vice.set(labels["actor_state"], bytes([DEAD]))
    vice.set(labels["taken"], b"\x05")
    vice.wait_pictures(5)
    before = saved_state(vice)
    good = open_menu(vice) and menu_line(vice, 4, S_SAVE)
    if good:
        until(vice, lambda: peek(vice, "pick") < 3, 30)
        vice.go(0.5)
        push(vice, 16)
        good = until(vice, lambda: peek(vice, "in_front") == 0, 90)
    print(f"disk: saved {good}")
    if not good:
        failures.append(f"the game cannot be saved (screen {peek(vice, 'which_screen')})")
        snapshot_screen(vice, out / "menu-save.png")
        return
    vice.wait_pictures(3)
    if not load(vice, 1, failures, "floor 2, to spoil the state"):
        return
    vice.set(0x346, b"\4")
    vice.wait_pictures(3)
    good = open_menu(vice) and menu_line(vice, 3, S_LOAD)
    if good:
        vice.go(3)
        snapshot_screen(vice, out / "menu-load.png")
        push(vice, 16)
        good = until(vice, lambda: peek(vice, "in_front") == 0, 90)
    if not good:
        failures.append("the saved game cannot be loaded")
        snapshot_screen(vice, out / "menu-load.png")
        return
    vice.wait_pictures(5)
    after = saved_state(vice)
    wrong = [name for name in before if before[name] != after[name]]
    share = None
    use_floor(0)
    print(f"disk: loaded again; differs in {wrong or 'nothing'}")
    if wrong:
        failures.append(f"a loaded game differs in {wrong}")
    vice.hidden = 16 | 32
    vice.set(0x346, b"\0")
    share = walls_agree(vice, [tuple(meta["start"])] + open_places(3))
    print(f"disk: the walls afterwards {share:.1f}% as the reference")
    if share < 90:
        failures.append("the view is wrong after a load")
    vice.hidden = 0


def check_disk_again(exe, disk, cartridge, failures, port=6502):
    """Another machine and the same disk: the high scores are there, and the saved game loads from the title."""
    vice = Vice(exe, port=port, cartridge=cartridge, disk=disk)
    try:
        use_floor(0)
        good = until(vice, lambda: on_screen(vice, S_TITLE), 90)
        names = [vice.get(labels["table"] + i * 12, 8).decode("ascii", "replace").strip() for i in range(7)] if good else []
        good = good and go_to(vice, 16, lambda: on_screen(vice, S_MENU)) and menu_line(vice, 3, S_LOAD)
        if good:
            vice.go(3)
            push(vice, 16)
            good = until(vice, lambda: peek(vice, "in_front") == 0, 90)
            vice.wait_pictures(5)
        got = (peek(vice, "health"), peek(vice, "ammo"), f"{peek(vice, 'score', 3):x}") if good else None
        print(f"disk, another run: high scores {names[:3]}, the saved game from the title {good}: {got}")
        if not any(n.startswith("B") and n != "BEVYWOLF" for n in names) or got != (55, 33, "12300"):
            failures.append("the disk does not keep the scores and the game")
    finally:
        vice.close()


def check(vice, count, out):
    failures = []
    if not check_boot(vice, failures, out):
        return failures
    if vice.reu:
        on = vice.word(labels["reuon"], 1)
        print(f"REU: {'found and filled' if on else 'NOT FOUND'}")
        if not on:
            failures.append("the REU is not found")
    elif vice.word(labels["reuon"], 1):
        failures.append("an REU is seen where there is none")
    vice.hidden = 16 | 32     # walls alone, and nobody about
    vice.set(0x346, b"\0")

    # --- geometry and pictures ------------------------------------------------------------------
    start = tuple(meta["start"])
    poses = [start] + open_places(count)
    columns = level_off = tex_wrong = u_off = 0
    same_cells = total_cells = 0
    shots = []
    for number, (x, z, angle) in enumerate(poses):
        vice.pose(x, z, angle)
        vice.wait_pictures(3)
        opened = vice.get(0x740, 64)
        colp, colt = vice.get(0x7c0, 40), vice.get(0x6a0, 40)
        screen = cells(vice.screen())
        wanted = []
        for column in range(40):
            height, tex, _ = cast(x / 256, z / 256, angle, column, opened)
            wanted.append(column_colours(height, tex))
            got = colp[column]
            columns += 1
            level_off += abs(got - heights.index(height)) > 1
            if colt[column] >> 4 != tex >> 4:
                tex_wrong += 1
            elif min((colt[column] - tex) & 15, (tex - colt[column]) & 15) > 1:
                u_off += 1
            # what is on the screen must be what the painter for the chosen column gives
            if screen[column] != column_colours(heights[got], colt[column]):
                failures.append(f"pose {number} column {column}: the screen does not hold the chosen column")
            same_cells += sum(a == b for a, b in zip(screen[column], wanted[-1]))
            total_cells += 40
        shots.append((screen, wanted))
    print(f"{len(poses)} places, {columns} columns: height more than one step off {level_off}, other texture {tex_wrong}, "
          f"texture column more than one off {u_off}; {100 * same_cells / total_cells:.1f}% of blocks as the reference")
    if level_off > columns * 0.01 or tex_wrong > columns * 0.03 or u_off > columns * 0.03:
        failures.append("the walls differ too much from the reference")

    from PIL import Image
    sheet = Image.new("RGB", (660, 170 * 6), (255, 0, 255))
    for row, (screen, wanted) in enumerate(shots[:6]):
        sheet.paste(picture(screen), (0, 170 * row))
        sheet.paste(picture(wanted), (340, 170 * row))
    sheet.save(out / "c64-left-reference-right.png")

    # what the video chip shows, at the start
    vice.pose(*start)
    vice.wait_pictures(4)
    vice.set(0xd015, b"\xf0")
    vice.wait_pictures(3)
    width, left, top, inner_w, inner_h, pixels = vice.display()
    vice.set(0xd015, b"\xff")
    palette = vice.call(0x91, b"\x01")
    colours, at = [], 2
    for _ in range(struct.unpack_from("<H", palette)[0]):
        size = palette[at]
        colours.append(tuple(palette[at + 1:at + 4]))
        at += size + 1
    shown = Image.new("RGB", (width, len(pixels) // width))
    shown.putdata([colours[p] for p in pixels[:width * (len(pixels) // width)]])
    shown.save(out / "vice-start.png")
    screen = cells(vice.screen())
    seen = sum(pixels[(top + half * 4 + 1) * width + left + x * 8 + 3] == screen[x][half] for x in range(40) for half in range(40))
    print(f"video output: {seen}/1600 blocks show the colour in screen memory")
    if seen != 1600:
        failures.append("the video output does not match screen memory")

    # --- joystick, walls and a door ---------------------------------------------------------------
    def position():
        return struct.unpack("<HHH", vice.get(0x340, 6))

    def hold(value, pictures):
        """Holds the joystick for this many pictures of the machine's own time."""
        vice.joystick(value)
        vice.wait_pictures(pictures)
        vice.joystick(0)
        vice.wait_pictures(2)

    vice.pose(*start)
    vice.wait_pictures(2)
    hold(4, 3)
    turned = position()[2]
    vice.pose(*start)
    hold(8, 3)
    right = position()[2]
    vice.pose(*start)
    hold(1, 3)
    ahead = position()[:2]
    print(f"joystick: start {start}, left gives angle {turned}, right {right}, up moves to {ahead}")
    if turned == start[2] or right == start[2] or ahead == start[:2]:
        failures.append("the joystick does not move the player")
    # long walk ahead: must end in the open, the half width away from anything solid
    hold(1, 60)
    x, z = position()[:2]
    inside = [(a, b) for a in (x - 64, x + 64) for b in (z - 64, z + 64) if 0 < grid[(b >> 8) * 64 + (a >> 8)] < 128]
    print(f"walking on ahead ends at tile ({x / 256:.2f}, {z / 256:.2f}), corners inside a wall: {len(inside)}")
    if inside:
        failures.append("the player walked into a wall")

    number, (door_x, door_z, vertical) = next((i, d) for i, d in enumerate(meta["doors"])
                                              if not grid[(d[1] - 1 + d[2]) * 64 + d[0] - d[2]])
    before = (door_x * 256 - 160, door_z * 256 + 128, 0) if vertical else (door_x * 256 + 128, door_z * 256 - 160, 256)
    vice.pose(*before)
    vice.wait_pictures(3)
    hold(1, 20)
    stopped = position()[0 if vertical else 1]
    hold(16, 3)
    vice.wait_pictures(20)
    opened = vice.get(0x740 + number, 1)[0]
    hold(1, 20)
    through = position()[0 if vertical else 1]
    edge = (door_x if vertical else door_z) * 256
    print(f"door {number} at ({door_x}, {door_z}): shut, the player stops at {stopped / 256:.2f} (door cell starts {edge / 256:.0f}); "
          f"after fire it is {opened}/255 open and the player reaches {through / 256:.2f}")
    if stopped > edge - 60 or opened < 210 or through < edge + 128:
        failures.append("the door does not work")
    vice.pose(*start)
    vice.wait_time(80)
    closed = vice.get(0x740 + number, 1)[0]
    print(f"left alone, the door is {closed}/255 open")
    if closed:
        failures.append("the door does not close")
    # part of the way open, against the reference
    vice.pose(*before)
    vice.wait_pictures(3)
    vice.set(0x740 + number, bytes([110]))  # shut in state, so it stays there
    vice.wait_pictures(4)
    part = vice.get(0x740, 64)
    screen = cells(vice.screen())
    wanted = [column_colours(*cast(before[0] / 256, before[1] / 256, before[2], c, part)[:2]) for c in range(40)]
    same = sum(a == b for c in range(40) for a, b in zip(screen[c], wanted[c]))
    print(f"door {part[number]}/255 open: {same / 16:.1f}% of blocks as the reference")
    if not 0 < part[number] < 255 or same < 1440:
        failures.append("the half open door is drawn wrong")
    from PIL import Image
    sheet = Image.new("RGB", (660, 160), (255, 0, 255))
    sheet.paste(picture(screen), (0, 0))
    sheet.paste(picture(wanted), (340, 0))
    sheet.save(out / "door.png")
    check_bar_and_gun(vice, out, failures)
    check_face(vice, failures)
    check_space(vice, failures)
    check_mouse(vice, failures)
    check_keys(vice, failures)
    vice.hidden = 32
    check_things(vice, out, failures)      # before the secret wall moves: the reference has the map as it was
    check_pickups(vice, failures)
    vice.hidden = 0
    check_actors(vice, out, failures)
    vice.hidden = 16 | 32
    vice.set(0x346, b"\0")
    check_pushwalls(vice, out, failures)
    check_front(vice, out, failures)
    check_disk(vice, out, failures)
    vice.hidden = 16 | 32
    vice.set(0x346, b"\0")
    if vice.reu:
        check_reu(vice, failures)       # walking through the floor picks things up
    check_floors(vice, out, failures)      # last: it leaves floor 1
    check_features(vice, out, failures)
    check_gameplay(vice, out, failures)
    vice.hidden = 0
    return failures


def check_sound(vice, failures):
    """The SID's registers: a track playing on the three voices, and an effect taking the third and giving it back.
    What it sounds like is for ears: see --record."""
    print("sound:")
    vice.set(0x346, bytes([4]))
    vice.pose(*meta["start"])
    vice.wait_pictures(4)
    heard = [set(), set(), set()]
    for _ in range(300):
        registers = vice.get(0xd400, 25)
        for voice in range(3):
            if registers[voice * 7 + 4] & 1:
                heard[voice].add(registers[voice * 7] | registers[voice * 7 + 1] << 8)
        vice.go(0.01)
    volume = vice.get(0xd418, 1)[0] & 15
    print(f"  track {vice.word(labels['song'], 1)}: pitches struck on the three voices {[len(h) for h in heard]}, volume {volume}")
    if not all(heard) or max(len(h) for h in heard) < 2 or volume != 15:
        failures.append("the music does not play on the three voices")
    before = vice.word(labels["ammo"], 1)
    vice.poke_byte(labels["ammo"], 8)
    vice.joystick(16)
    loudest, taken = 0, None
    for _ in range(40):
        vice.go(0.003)
        priority = vice.word(labels["sfx_prio"], 1)
        if priority > loudest:
            loudest, taken = priority, vice.get(0xd40e, 7)
            vice.joystick(0)    # held for three seconds, fire stops the game at the menu
    vice.joystick(0)
    vice.go(0.3)
    after = vice.word(labels["sfx_prio"], 1)
    print(f"  a shot: priority {loudest}, third voice {taken.hex(' ') if taken else '-'}, then priority {after}")
    if not loudest or after:
        failures.append("the shot is not heard, or does not end")
    vice.poke_byte(labels["ammo"], before)
    vice.set(0x346, b"\0")


def record(exe, path, seconds, cartridge):
    """Sound as the emulated SID makes it, into a WAV file: the track of floor 1, with a few shots."""
    vice = Vice(exe, cartridge=cartridge, sound=["-sounddev", "wav", "-soundarg", str(path)], warp=False)
    try:
        vice.go(3)
        start_game(vice, [])
        vice.go(2)
        vice.set(0x346, bytes([4]))
        for _ in range(int(seconds / 2)):
            vice.joystick(16)
            vice.go(0.4)
            vice.joystick(0)
            vice.go(1.6)
    finally:
        vice.close()
    print(f"recorded {path}: {path.stat().st_size} bytes")


def measure(vice, place, flags):
    """Cycles per picture: all of it, casting, painting."""
    vice.pose(*place)
    vice.set(0x346, bytes([flags]))
    vice.wait_pictures(4)

    def sample():
        data = vice.get(0x348, 10)
        low, high = vice.get(0xdd04, 2), vice.get(0xdd06, 2)
        return (int.from_bytes(data[0:2], "little"), int.from_bytes(data[2:6], "little"), int.from_bytes(data[6:10], "little"),
                int.from_bytes(low + high, "little"))

    a = sample()
    vice.wait_pictures(128, 120)
    b = sample()
    vice.set(0x346, b"\0")
    pictures = (b[0] - a[0]) & 0xffff
    return ((a[3] - b[3]) & 0xffffffff) / pictures, (b[1] - a[1]) / pictures, (b[2] - a[2]) / pictures


def main():
    args = argparse.ArgumentParser()
    args.add_argument("--vice", default=os.environ.get("X64SC", "x64sc"))
    args.add_argument("--poses", type=int, default=60)
    args.add_argument("--port", type=int, default=6502, help="of VICE's monitor: runs at the same time need their own, and their own c64/build")
    args.add_argument("--reu", action="store_true", help="with a 512 K RAM expansion")
    args.add_argument("--all-floors", action="store_true", help="also load and look at each of the 60 floors")
    args.add_argument("--gmod2", action="store_true", help="the same banks behind a GMod2 header")
    args.add_argument("--record", action="store_true", help="only record the sound into c64/build/check/sound.wav")
    args = args.parse_args()
    out = build / "check"
    out.mkdir(exist_ok=True)
    cartridge = "bevywolf-gmod2.crt" if args.gmod2 else "bevywolf.crt"
    if args.record:
        record(args.vice, out / "sound.wav", 20, cartridge)
        return
    disk = out / "save.d64"
    disk.unlink(missing_ok=True)
    empty_disk(disk)
    vice = Vice(args.vice, port=args.port, reu=args.reu, cartridge=cartridge, disk=disk)
    try:
        failures = check(vice, args.poses, out)
        if args.all_floors:
            check_all_floors(vice, failures)
        vice.hidden = 0
        vice.set(0x346, b"\0")
        load(vice, 0, failures, "back to floor 1")
        check_sound(vice, failures)
        print("\ncycles per picture (PAL, emulated); casting and painting include the video chip's stolen cycles")
        places = [("start", tuple(meta["start"]))] + [(f"place {i + 1}", p) for i, p in enumerate(open_places(3))]
        for label, flags in (("turning, every column painted", 3), ("turning, unchanged columns skipped", 2), ("standing still", 0)):
            for name, place in places if flags == 3 else places[:1]:
                total, casting, painting = measure(vice, place, flags)
                print(f"  {label:36} {name:8} {total:8.0f} = {PAL_HZ / total:5.1f} pictures/s  casting {casting:7.0f}  painting {painting:6.0f}")
    finally:
        vice.close()
    check_disk_again(args.vice, disk, cartridge, failures, args.port)
    for failure in failures[:20]:
        print("FAIL:", failure)
    print("all checks passed" if not failures else f"{len(failures)} failures")
    sys.exit(bool(failures))


if __name__ == "__main__":
    main()

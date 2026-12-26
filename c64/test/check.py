"""Runs the program in VICE and checks what it draws against a floating point caster on the PC.

    python c64/test/check.py [--vice <x64sc>] [--poses 60]

Needs a built c64/build/. Writes pictures to c64/build/check/. All times are the emulated machine's."""

import argparse
import json
import math
import os
import pathlib
import random
import socket
import struct
import subprocess
import sys
import time

here = pathlib.Path(__file__).resolve().parent
build = here.parent / "build"
PAL_HZ = 985248
C64 = [(0, 0, 0), (255, 255, 255), (104, 55, 43), (112, 164, 178), (111, 61, 134), (88, 141, 67), (53, 40, 121), (184, 199, 111),
       (111, 79, 37), (67, 57, 0), (154, 103, 89), (68, 68, 68), (108, 108, 108), (154, 210, 132), (108, 94, 181), (149, 149, 149)]

meta = json.loads((build / "meta.json").read_text())
grid = (build / "map.bin").read_bytes()
texture = (build / "tex.bin").read_bytes()
table = (build / "meta.bin").read_bytes()
wall_ns, wall_ew, door_tex, door_vert = (table[i:i + 64] for i in range(0, 256, 64))
heights = meta["heights"]


class Vice:
    def __init__(self, exe, port=6502):
        command = [exe, "-default", "-pal", "-warp", "-sounddev", "dummy", "-binarymonitor", "-binarymonitoraddress",
                   f"ip4://127.0.0.1:{port}", "-autostartprgmode", "1", str(build / "bevywolf.prg")]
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

    def get(self, at, count):
        return self.call(0x01, struct.pack("<BHHBH", 0, at, at + count - 1, 0, 0))[2:]

    def word(self, at, size=2):
        return int.from_bytes(self.get(at, size), "little")

    def set(self, at, data):
        self.call(0x02, struct.pack("<BHHBH", 0, at, at + len(data) - 1, 0, 0) + data)

    def go(self, seconds):
        self.call(0xaa)
        time.sleep(seconds)

    def joystick(self, value):
        """Port 2: 1 up, 2 down, 4 left, 8 right, 16 fire. VICE's joystick command does not reach the port when
        nothing is plugged in on the PC, so the lines are pulled low from the port itself (output, low)."""
        self.set(0xdc00, bytes([0xff ^ value]))
        self.set(0xdc02, bytes([value]))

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

    def pose(self, x, z, angle):
        self.set(0x340, struct.pack("<HHH", x, z, angle))

    def screen(self):
        return self.get(0x4000 + 0x400 * self.get(0x352, 1)[0], 800)


def cast(x, z, angle, column, opened):
    """The reference: (height in half rows, texture byte, depth)."""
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
        cell = grid[tz * 64 + tx]
        if not cell:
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
        mirror = dx >= 0 if vertical else dz < 0
        tex, distance = door_tex[number], middle
        break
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


def check(vice, count, out):
    failures = []
    vice.go(3)
    vice.wait_pictures(3)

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
    width, left, top, inner_w, inner_h, pixels = vice.display()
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
    vice.wait_pictures(160)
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
    if not 0 < part[number] < 255 or same < 1500:
        failures.append("the half open door is drawn wrong")
    from PIL import Image
    sheet = Image.new("RGB", (660, 160), (255, 0, 255))
    sheet.paste(picture(screen), (0, 0))
    sheet.paste(picture(wanted), (340, 0))
    sheet.save(out / "door.png")
    return failures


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
    args = args.parse_args()
    out = build / "check"
    out.mkdir(exist_ok=True)
    vice = Vice(args.vice)
    try:
        failures = check(vice, args.poses, out)
        print("\ncycles per picture (PAL, emulated); casting and painting include the video chip's stolen cycles")
        places = [("start", tuple(meta["start"]))] + [(f"place {i + 1}", p) for i, p in enumerate(open_places(3))]
        for label, flags in (("turning, every column painted", 3), ("turning, unchanged columns skipped", 2), ("standing still", 0)):
            for name, place in places if flags == 3 else places[:1]:
                total, casting, painting = measure(vice, place, flags)
                print(f"  {label:36} {name:8} {total:8.0f} = {PAL_HZ / total:5.1f} pictures/s  casting {casting:7.0f}  painting {painting:6.0f}")
    finally:
        vice.close()
    for failure in failures[:20]:
        print("FAIL:", failure)
    print("all checks passed" if not failures else f"{len(failures)} failures")
    sys.exit(bool(failures))


if __name__ == "__main__":
    main()

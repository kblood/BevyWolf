"""A formatted, empty 1541 disk for saved games and high scores."""


def empty_disk(path):
    """A formatted, empty 1541 disk for saved games and high scores. One that is there is left alone."""
    if path.exists():
        return
    sectors = [21 if t <= 17 else 19 if t <= 24 else 18 if t <= 30 else 17 for t in range(1, 36)]
    disk = bytearray(256 * sum(sectors))
    bam = bytearray(256)
    bam[0:3] = bytes([18, 1, 0x41])
    for track, count in enumerate(sectors, 1):
        free = (1 << count) - 1
        if track == 18:
            free &= ~3          # this sector and the directory's first
        bam[4 * track:4 * track + 4] = bytes([bin(free).count("1")]) + free.to_bytes(3, "little")
    bam[0x90:0xab] = b"BEVYWOLF".ljust(18, b"\xa0") + b"BW\xa02A".ljust(9, b"\xa0")
    start = 256 * sum(sectors[:17])
    disk[start:start + 256] = bam
    disk[start + 257] = 0xff
    path.write_bytes(disk)

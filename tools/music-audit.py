"""Summarize local BevyWolf music builds without exporting note sequences."""
from collections import Counter
import argparse
from pathlib import Path
from math import log2
from statistics import median
import re
import struct

ROOT = Path(__file__).resolve().parents[1]

def hotspots(events):
    """Rank fixed two-second windows on the 50 Hz converter timeline."""
    for (window, reason), count in sorted(events.items(), key=lambda item: (-item[1], item[0]))[:3]:
        print(f"    {window * 2:5.1f}–{window * 2 + 2:5.1f} s: {count} {reason}")


def sid(build, only_track=None):
    constants = (build / "data.inc").read_text()
    bank = int(re.search(r"SOUNDS_BANK = (\d+)", constants)[1])
    address = int(re.search(r"SOUNDS_AT = \$(\w+)", constants)[1], 16)
    cart = (build / "cart.bin").read_bytes()
    pitch_words = (35642, 37762, 40007, 42386, 44907, 47577, 50406,
                   53403, 56579, 59943, 63508, 65535)

    def offset(bank, address):
        return (bank - 8) * 8192 + address - 0x8000

    def voice(track, position, events, converted):
        jumps = short = count = 0
        tick = 0
        previous = None
        remaining = resume = 0
        instrument = 0
        while track[position] != 255:
            if track[position] == 192:
                target, remaining = struct.unpack_from("<HB", track, position + 1)
                resume = position + 4
                position = target
            token = track[position]
            position += 1
            if token < 96:
                count += 1
                length = track[position]
                if length == 1:
                    short += 1
                    events[tick // 100, "one-frame segments"] += 1
                if previous is not None and abs(token - previous) >= 12:
                    jumps += 1
                    events[tick // 100, "octave jumps"] += 1
                if not track[1 + instrument * 4] & 0x80:
                    octave, semitone = divmod(token, 12)
                    word = (33643 >> (6 - octave) if semitone == 11 and octave < 7
                            else pitch_words[semitone] >> (7 - octave))
                    hz = word * 985248 / (1 << 24)
                    converted.append((tick / 50, (tick + length) / 50, hz))
                tick += length
                previous = token
                position += 1
            elif token < 128:
                tick += token - 95
                if token - 95 >= 5:
                    previous = None
            elif token < 192:
                instrument = token & 63
            if remaining:
                remaining -= 1
                if remaining == 0:
                    position = resume
        return count, short, jumps

    print("C64 — segments, one-frame segments, adjacent octave jumps (per voice)")
    for song in range(27):
        if only_track is not None and song != only_track:
            continue
        track_bank, start = struct.unpack_from("<BH", cart, offset(bank, address) + song * 3)
        if track_bank:
            track = cart[offset(track_bank, start):]
            positions = struct.unpack_from("<3H", track, 1 + track[0] * 4)
            events = Counter()
            converted = []
            print(f"{song:02}:", *(voice(track, pos, events, converted) for pos in positions))
            hotspots(events)
            print("  Comparison against IMF carrier pitch (SID noise excluded):")
            result = compare(reference(song, carrier=True), sorted(converted))
            if only_track is not None:
                return result


def reference(song=3, carrier=False):
    assets = ROOT / "amiga/assets"
    head = (assets / "AUDIOHED.WL6").read_bytes()
    audio = (assets / "AUDIOT.WL6").read_bytes()
    offset, = struct.unpack_from("<I", head, (261 + song) * 4)
    size, = struct.unpack_from("<H", audio, offset)
    registers = bytearray(256)
    active = {}
    notes = []
    tick = 0
    for reg, value, delay in struct.iter_unpack("<BBH", audio[offset + 2:offset + 2 + size]):
        registers[reg] = value
        if 176 <= reg < 185:
            if reg in active:
                start, hz = active.pop(reg)
                notes.append((start, tick / 700, hz))
            if value & 32:
                hz = (registers[reg - 16] + (value & 3) * 256) * 49716 / (1 << (20 - ((value >> 2) & 7)))
                if carrier:
                    slot = (0, 1, 2, 8, 9, 10, 16, 17, 18)[reg - 176] + 3
                    hz *= (0.5, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 10, 12, 12, 15, 15)[registers[0x20 + slot] & 15]
                if hz > 20:
                    active[reg] = (tick / 700, hz)
        tick += delay
    notes.extend((start, tick / 700, hz) for start, hz in active.values())
    return sorted(notes)


def compare(original, converted):
    remaining = set(range(len(original)))
    timing, pitch, duration = [], [], []
    events = Counter()
    unmatched = []
    for start, end, hz in converted:
        candidates = []
        for i in remaining:
            expected, _, expected_hz = original[i]
            delay = start - expected
            if -0.021 <= delay <= 0.081:
                cents = abs(1200 * log2(hz / expected_hz))
                if cents <= 50:
                    candidates.append((cents, abs(delay), i))
        if not candidates:
            unmatched.append((start, end, hz))
            continue
        cents, delay, i = min(candidates, key=lambda match: (match[1], match[0], match[2]))
        remaining.remove(i)
        expected, release, _ = original[i]
        timing.append(delay * 1000)
        pitch.append(cents)
        loss = (release - expected) - (end - start)
        duration.append(abs(loss) * 1000)
        if loss >= 0.04:
            events[int(expected // 2), "notes shortened by at least 40 ms"] += 1
    print(f"  matched {len(timing)}/{len(original)} reference notes; "
          f"{len(converted) - len(timing)} unmatched converted attacks")
    if timing:
        print(f"  median absolute error: onset {median(timing):.1f} ms, "
              f"pitch {median(pitch):.1f} cents, duration {median(duration):.1f} ms")
    alternatives = []
    for j, (start, end, hz) in enumerate(unmatched):
        for i in remaining:
            expected, release, expected_hz = original[i]
            delay = abs(start - expected)
            if delay > 0.18:
                continue
            cents = abs(1200 * log2(hz / expected_hz))
            if cents <= 50:
                label, penalty = "timing shifts", cents / 100
            elif abs(cents - 1200) <= 50 or abs(cents - 2400) <= 50:
                label, penalty = "octave shifts", 0.8
            elif cents <= 200:
                label, penalty = "nearby pitches", cents / 100
            else:
                continue
            duration_error = abs((end - start) - (release - expected))
            score = delay / 0.05 + penalty + min(duration_error / 0.1, 2)
            alternatives.append((score, i, j, label))
    used = set()
    counts = Counter()
    for _, i, j, label in sorted(alternatives):
        if i not in remaining or j in used:
            continue
        remaining.remove(i)
        used.add(j)
        counts[label] += 1
        events[int(original[i][0] // 2), "possible " + label] += 1
    print("  possible additional matches: " + (", ".join(f"{n} {label}" for label, n in counts.items()) or "none"))
    print(f"  still unmatched: {len(remaining)} reference notes, {len(unmatched) - len(used)} converted attacks")
    for i in remaining:
        events[int(original[i][0] // 2), "unmatched reference notes"] += 1
    hotspots(events)
    return (len(timing), len(used), len(remaining), len(unmatched) - len(used),
            sum(error >= 40 for error in duration))


def compare_builds(baseline, candidate, track):
    results = []
    for build in (baseline, candidate):
        print(f"\n{build}")
        results.append(sid(build, track))
    if any(result is None for result in results):
        raise SystemExit("Selected track must exist in both builds")
    print("\nCandidate minus baseline")
    for label, before, after in zip(
        ("close matches", "possible additional matches", "unmatched reference notes",
         "unmatched converted attacks", "close matches with duration error of at least 40 ms"),
        *results,
    ):
        print(f"  {label}: {before} -> {after} ({after - before:+})")


def paula(model, original):
    data = (ROOT / model / "build/volume/data/music.dat").read_bytes()
    offsets = struct.unpack_from(">6I", data, 4)
    print(f"{model} — first floor (track 4)")
    tick = 0
    active = {}
    lengths = []
    replacements = 0
    events = Counter()
    converted = []
    for delay, channel, volume, period, wave in struct.iter_unpack(">HBBHH", data[offsets[4]:offsets[5]]):
        tick += delay
        if channel == 255:
            break
        if channel in active:
            start, hz = active.pop(channel)
            converted.append((start / 50, tick / 50, hz))
            lengths.append(tick - start)
            if tick - start == 1:
                events[start // 100, "one-frame attacks"] += 1
            if volume:
                events[tick // 100, "voice replacements"] += 1
            replacements += bool(volume)
        if volume:
            active[channel] = (tick, 3546895 / (period * (128 >> (wave >> 10))))
    lengths.extend(tick - start for start, _ in active.values())
    converted.extend((start / 50, tick / 50, hz) for start, hz in active.values())
    print(f"  {len(lengths)} attacks, {sum(n == 1 for n in lengths)} last 20 ms, "
          f"{replacements} replace an active note")
    hotspots(events)
    compare(original, sorted(converted))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--compare-c64", nargs=2, type=Path, metavar=("BEFORE", "AFTER"))
    parser.add_argument("--track", type=int, choices=range(27), default=3)
    args = parser.parse_args()
    if args.compare_c64:
        compare_builds(*args.compare_c64, args.track)
    else:
        sid(ROOT / "c64/build")
        original = reference()
        paula("a500", original)
        paula("a1200", original)

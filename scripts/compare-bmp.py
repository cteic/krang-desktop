#!/usr/bin/env python3
"""Compare two uncompressed BMP pictures of the window.

Prints the share of pixels that differ by more than a small step in any
channel, and exits 1 when that share is over the limit. Fonts and the GPU
round a few edge pixels differently from run to run, so a strict equality
test would fail on nothing a person can see.

    compare-bmp.py golden.bmp fresh.bmp [limit-percent]
"""
import struct
import sys

STEP = 24  # of 255: below this a pixel counts as the same


def read(path):
    data = open(path, "rb").read()
    if data[:2] != b"BM":
        sys.exit(f"{path}: not a BMP file")
    start, = struct.unpack_from("<I", data, 10)
    width, height = struct.unpack_from("<ii", data, 18)
    bits, packing = struct.unpack_from("<HI", data, 28)
    if bits not in (24, 32) or packing not in (0, 3):
        sys.exit(f"{path}: {bits}-bit, packing {packing} is not supported")
    size = bits // 8
    stride = (width * size + 3) & ~3
    rows = range(abs(height))
    if height > 0:  # stored bottom row first
        rows = reversed(rows)
    pixels = []
    for row in rows:
        line = data[start + row * stride : start + row * stride + width * size]
        pixels.append([line[i : i + 3] for i in range(0, len(line), size)])
    return width, abs(height), pixels


def main():
    limit = float(sys.argv[3]) if len(sys.argv) > 3 else 0.02
    wide, high, golden = read(sys.argv[1])
    fresh_wide, fresh_high, fresh = read(sys.argv[2])
    if (wide, high) != (fresh_wide, fresh_high):
        print(f"size {fresh_wide}x{fresh_high}, expected {wide}x{high}")
        sys.exit(1)
    changed = 0
    for old_row, new_row in zip(golden, fresh):
        if old_row == new_row:
            continue
        for old, new in zip(old_row, new_row):
            if old != new and max(abs(a - b) for a, b in zip(old, new)) > STEP:
                changed += 1
    share = 100.0 * changed / (wide * high)
    print(f"{share:.3f}% of pixels differ, limit {limit}%")
    sys.exit(1 if share > limit else 0)


if __name__ == "__main__":
    main()

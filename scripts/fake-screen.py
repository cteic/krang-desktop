"""Draws a made-up phone app, for the stand-ins for simctl and adb.

  fake-screen.py png <file>    a PNG, as a picture from a simulator
  fake-screen.py raw [place]   what `adb exec-out screencap` sends

A place is where the app stands after a tap: `list`, `swim` for one line of
the list, or `logged` after its button.

The app is invented: a tide curve over a list. It has no words, so no font
is needed and the picture is the same on every Mac.
"""
import math
import struct
import sys
import zlib

W, H = 402, 874
PAPER, INK, SOFT = (244, 247, 250), (28, 42, 58), (205, 214, 224)
SEA, DEEP, SAND = (74, 144, 196), (38, 92, 140), (236, 190, 112)

rows = [bytearray(bytes(PAPER) * W) for _ in range(H)]


def box(x, y, w, h, colour, round_by=0):
    for line in range(h):
        edge = min(line, h - 1 - line)
        cut = 0
        if edge < round_by:
            cut = round_by - int(math.sqrt(round_by**2 - (round_by - edge - 0.5) ** 2))
        left, width = x + cut, w - 2 * cut
        rows[y + line][left * 3 : (left + width) * 3] = bytes(colour) * width


box(28, 22, 44, 12, INK, 6)  # the clock
box(340, 22, 34, 12, INK, 4)  # the battery
box(141, 12, 120, 32, INK, 16)
box(24, 84, 190, 26, INK, 8)  # a title
box(24, 122, 130, 12, SOFT, 6)
box(16, 160, 370, 232, (255, 255, 255), 20)  # the tide
tide = [int(286 - 52 * math.sin(x / 370 * 4 * math.pi + 0.6)) for x in range(370)]
for y in range(230, 372):
    for x in range(12, 358):
        if y >= tide[x]:
            rows[y][(16 + x) * 3 : (17 + x) * 3] = bytes(DEEP if y < tide[x] + 3 else SEA)
box(196, 214, 18, 18, SAND, 9)
place = sys.argv[2] if sys.argv[1] == "raw" and len(sys.argv) > 2 else "list"
if place != "list":  # one swim: a week of columns and a button
    box(16, 416, 370, 342, (255, 255, 255), 20)
    box(32, 438, 28, 28, SEA, 14)
    box(76, 438, 150, 11, INK, 5)
    box(76, 457, 108, 8, SOFT, 4)
    for i, tall in enumerate([64, 102, 48, 120, 84, 138, 150 if place == "logged" else 18]):
        box(40 + i * 48, 650 - tall, 30, tall, SAND if i == 6 else SEA, 8)
    box(32, 684, 338, 52, SOFT if place == "logged" else DEEP, 18)
    box(150, 704, 102, 12, DEEP if place == "logged" else PAPER, 6)
for i in range(5 if place == "list" else 0):  # a list
    y = 416 + i * 70
    box(16, y, 370, 58, (255, 255, 255), 14)
    box(32, y + 15, 28, 28, SEA if i % 2 else SAND, 14)
    box(76, y + 15, 150 - 18 * (i % 3), 11, INK, 5)
    box(76, y + 34, 96 + 12 * (i % 2), 8, SOFT, 4)
    box(330, y + 24, 36, 10, SOFT, 5)
box(0, 786, W, 88, (255, 255, 255))
for i in range(4):
    box(42 + i * 88, 806, 26, 26, DEEP if i == 0 else SOFT, 9)
box(134, 858, 134, 5, INK, 2)

if sys.argv[1] == "png":

    def chunk(name, data):
        body = name + data
        return struct.pack(">I", len(data)) + body + struct.pack(">I", zlib.crc32(body))

    with open(sys.argv[2], "wb") as file:
        file.write(b"\x89PNG\r\n\x1a\n")
        file.write(chunk(b"IHDR", struct.pack(">IIBBBBB", W, H, 8, 2, 0, 0, 0)))
        file.write(chunk(b"IDAT", zlib.compress(b"".join(b"\0" + bytes(r) for r in rows))))
        file.write(chunk(b"IEND", b""))
else:
    out = sys.stdout.buffer
    # Width, height, the RGBA format and the sRGB colour space.
    out.write(struct.pack("<IIII", W, H, 1, 1))
    for row in rows:
        pixels = bytearray(b"\xff" * (W * 4))
        for channel in range(3):
            pixels[channel::4] = row[channel::3]
        out.write(pixels)

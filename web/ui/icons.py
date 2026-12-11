#!/usr/bin/env python3
"""Draws the web page's icons from Muxview's mark: an M in square cells with a
terminal's block cursor after it, in the page's dark colours. The Android
example's launcher icon is the same mark, in the same cells and colours
(android/example/src/main/res/drawable/ic_launcher_foreground.xml), and the
page draws it itself too (MuxviewMark in src/ui/kit.tsx).

    python3 web/ui/icons.py           # after changing the mark or its colours
    python3 web/ui/icons.py --check   # CI: public/icons is current

It writes web/ui/public/icons/: the tile a phone's home screen shows
(apple-touch-icon.png, cut to shape by iOS; maskable-512.png, cut to shape by
Android), the same tile with its corners cut for where nothing cuts them
(icon-192.png, icon-512.png), and the tab's icon (favicon.svg, favicon-32.png).
Plain Python, so the build needs no image library.
"""

import math
import struct
import sys
import zlib
from pathlib import Path

OUT = Path(__file__).resolve().parent / "public" / "icons"

GROUND = (0x0E, 0x0F, 0x11)
CELLS = (0xF2, 0xF3, 0xF5)
CURSOR = (0x4F, 0x86, 0xFB)

# The mark in the launcher icon's units, as x0, y0, x1, y1: 60 wide and 35 tall, its middle at (54, 54).
M = [(24, 36.5, 31, 71.5), (52, 36.5, 59, 71.5), (30, 43.5, 38, 50.5), (45, 43.5, 53, 50.5), (37, 49.5, 46, 57.5)]
BLOCK = [(66, 36.5, 84, 71.5)]
WIDTH = 60
# How much of a tile the mark spans: 120 of 180 px, two pixels to a unit, so the phone's icon has no soft edge.
SPAN = 120 / 180
# Android shows as little as the middle four fifths of a tile it cuts to shape, so the mark is that much smaller there.
MASKED = 0.8
# A tile's corner where nothing else cuts it, as a part of its side.
CORNER = 0.225

# The tab's icon on a 16 x 16 grid, two pixels to a cell at 16 px: the same M, the cursor after it.
TAB_M = [(1, 3, 3, 13), (9, 3, 11, 13), (3, 5, 5, 7), (7, 5, 9, 7), (5, 7, 7, 9)]
TAB_BLOCK = [(12, 3, 15, 13)]
TAB_CORNER = 3.5 / 16


def covered(low, high, size):
    """How much of each pixel in a row of `size` the stretch from low to high covers."""
    return [max(0.0, min(high, at + 1) - max(low, at)) for at in range(size)]


def corner_cover(x, y, size, radius):
    """How much of the pixel at x, y lies inside a square of `size` with round corners."""
    cx = radius if x < radius else size - radius if x + 1 > size - radius else None
    cy = radius if y < radius else size - radius if y + 1 > size - radius else None
    if cx is None or cy is None:
        return 1.0
    inside = 0
    for sub_y in range(8):
        for sub_x in range(8):
            if math.hypot(x + (sub_x + 0.5) / 8 - cx, y + (sub_y + 0.5) / 8 - cy) <= radius:
                inside += 1
    return inside / 64


def draw(size, layers, corner=0.0):
    """RGBA rows of a `size` tile: the ground, then each (colour, rectangles in pixels) over it."""
    pixels = [[GROUND] * size for _ in range(size)]
    for colour, rects in layers:
        cover = [[0.0] * size for _ in range(size)]
        for x0, y0, x1, y1 in rects:
            across, down = covered(x0, x1, size), covered(y0, y1, size)
            for y in range(max(0, math.floor(y0)), min(size, math.ceil(y1))):
                for x in range(max(0, math.floor(x0)), min(size, math.ceil(x1))):
                    cover[y][x] = max(cover[y][x], across[x] * down[y])
        for y in range(size):
            for x in range(size):
                part = cover[y][x]
                if part > 0:
                    pixels[y][x] = tuple(round(below + (above - below) * part) for below, above in zip(pixels[y][x], colour))
    radius = corner * size
    rows = []
    for y in range(size):
        row = bytearray()
        for x in range(size):
            alpha = round(255 * corner_cover(x, y, size, radius)) if radius else 255
            row += bytes(pixels[y][x]) + bytes([alpha])
        rows.append(bytes(row))
    return rows


def tile(size, corner=0.0, part=1.0):
    """The mark in the middle of a tile, at `part` of its usual size."""
    scale = part * SPAN * size / WIDTH
    place = lambda rects: [tuple(size / 2 + scale * (at - 54) for at in rect) for rect in rects]
    return draw(size, [(CELLS, place(M)), (CURSOR, place(BLOCK))], corner)


def tab(size):
    scale = size / 16
    place = lambda rects: [tuple(scale * at for at in rect) for rect in rects]
    return draw(size, [(CELLS, place(TAB_M)), (CURSOR, place(TAB_BLOCK))], TAB_CORNER)


def png(rows):
    size = len(rows)
    chunk = lambda kind, data: struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))
    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", size, size, 8, 6, 0, 0, 0))
            + chunk(b"IDAT", zlib.compress(b"".join(b"\x00" + row for row in rows), 9)) + chunk(b"IEND", b""))


def rows_of(data):
    """The rows of a PNG this file wrote, so --check compares pictures and not how zlib packed them."""
    at, packed = 8, b""
    while at < len(data):
        length, kind = struct.unpack(">I4s", data[at:at + 8])
        if kind == b"IDAT":
            packed += data[at + 8:at + 8 + length]
        at += 12 + length
    raw = zlib.decompress(packed)
    width = struct.unpack(">I", data[16:20])[0]
    step = 1 + 4 * width
    return [raw[row + 1:row + step] for row in range(0, len(raw), step)]


def hex_colour(colour):
    return "#%02x%02x%02x" % colour


def svg():
    path = lambda rects: "".join(f"M{x0} {y0}h{x1 - x0}v{y1 - y0}h{x0 - x1}z" for x0, y0, x1, y1 in rects)
    return (
        '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" shape-rendering="crispEdges">'
        f'<rect width="16" height="16" rx="3.5" fill="{hex_colour(GROUND)}" shape-rendering="geometricPrecision"/>'
        f'<path fill="{hex_colour(CELLS)}" d="{path(TAB_M)}"/>'
        f'<path fill="{hex_colour(CURSOR)}" d="{path(TAB_BLOCK)}"/>'
        "</svg>\n"
    )


PICTURES = {
    "apple-touch-icon.png": lambda: tile(180),
    "maskable-512.png": lambda: tile(512, part=MASKED),
    "icon-192.png": lambda: tile(192, CORNER),
    "icon-512.png": lambda: tile(512, CORNER),
    "favicon-32.png": lambda: tab(32),
}


def main():
    check = "--check" in sys.argv[1:]
    stale = []
    OUT.mkdir(parents=True, exist_ok=True)
    for name, rows in PICTURES.items():
        file = OUT / name
        rows = rows()
        if check:
            try:
                current = rows_of(file.read_bytes()) == rows
            except (OSError, struct.error, zlib.error):
                current = False
            if not current:
                stale.append(name)
        else:
            file.write_bytes(png(rows))
    file = OUT / "favicon.svg"
    if check:
        if not file.exists() or file.read_text() != svg():
            stale.append(file.name)
    else:
        file.write_text(svg())
    if stale:
        sys.exit(f"web/ui/public/icons is not current ({', '.join(stale)}): run python3 web/ui/icons.py")
    print("web/ui/public/icons is current" if check else f"Wrote {len(PICTURES) + 1} icons to {OUT}")


if __name__ == "__main__":
    main()

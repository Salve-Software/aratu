#!/usr/bin/env python3
"""Writes the avatars the `feed` scenario shows: 16 PNGs of 128 x 128, one hue each."""

import colorsys
import math
import struct
import zlib
from pathlib import Path

SIZE = 128
COUNT = 16


def chunk(kind, data):
    body = kind + data
    return struct.pack(">I", len(data)) + body + struct.pack(">I", zlib.crc32(body) & 0xFFFFFFFF)


def avatar(index):
    hue = index / COUNT
    rows = bytearray()
    for y in range(SIZE):
        rows.append(0)
        for x in range(SIZE):
            shade = 0.35 + 0.45 * (x + y) / (2 * SIZE)
            head = math.hypot(x - SIZE / 2, y - SIZE * 0.42) < SIZE * 0.2
            body = math.hypot(x - SIZE / 2, y - SIZE * 1.05) < SIZE * 0.42
            light = 0.85 if head or body else shade
            red, green, blue = colorsys.hls_to_rgb(hue, light, 0.55)
            rows += bytes(round(channel * 255) for channel in (red, green, blue))
    header = struct.pack(">IIBBBBB", SIZE, SIZE, 8, 2, 0, 0, 0)
    return (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", header)
        + chunk(b"IDAT", zlib.compress(bytes(rows), 9))
        + chunk(b"IEND", b"")
    )


def main():
    folder = Path(__file__).resolve().parent / "avatars"
    folder.mkdir(exist_ok=True)
    for index in range(COUNT):
        (folder / f"{index:02}.png").write_bytes(avatar(index))


if __name__ == "__main__":
    main()

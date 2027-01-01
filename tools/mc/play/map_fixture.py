#!/usr/bin/env python3
# tools/mc/play/map_fixture.py <out.dat> -- a locked 1.20.1 map file with four colour quadrants and one named red banner,
# so that both clients get a known picture from the server.
import gzip
import struct
import sys

SIDE = 128
HALF = 64
MARGIN = 8
# packed colour ids (base * 4 + shade 2): red, water blue, grass green, yellow
QUADRANTS = [28 * 4 + 2, 12 * 4 + 2, 1 * 4 + 2, 18 * 4 + 2]


def name(s):
    raw = s.encode()
    return struct.pack(">H", len(raw)) + raw


def tag(kind, key, payload):
    return bytes([kind]) + name(key) + payload


def compound(*tags):
    return b"".join(tags) + b"\x00"


def colors():
    out = bytearray()
    for y in range(SIDE):
        for x in range(SIDE):
            inside = MARGIN <= x < SIDE - MARGIN and MARGIN <= y < SIDE - MARGIN
            out.append(QUADRANTS[(x >= HALF) + 2 * (y >= HALF)] if inside else 0)
    return bytes(out)


def main():
    pos = compound(tag(3, "X", struct.pack(">i", 30)), tag(3, "Y", struct.pack(">i", -60)), tag(3, "Z", struct.pack(">i", -30)))
    banner = compound(tag(10, "Pos", pos), tag(8, "Name", name('{"text":"HOME"}')), tag(8, "Color", name("black")))
    data = compound(
        tag(8, "dimension", name("minecraft:overworld")),
        tag(3, "xCenter", struct.pack(">i", 0)),
        tag(3, "zCenter", struct.pack(">i", 0)),
        tag(1, "scale", b"\x00"),
        tag(1, "trackingPosition", b"\x01"),
        tag(1, "unlimitedTracking", b"\x00"),
        tag(1, "locked", b"\x01"),
        tag(7, "colors", struct.pack(">i", SIDE * SIDE) + colors()),
        tag(9, "banners", b"\x0a" + struct.pack(">i", 1) + banner),
    )
    root = tag(10, "", compound(tag(10, "data", data), tag(3, "DataVersion", struct.pack(">i", 3465))))
    with gzip.open(sys.argv[1], "wb") as f:
        f.write(root)


if __name__ == "__main__":
    main()

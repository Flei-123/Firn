#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""OpenType/CFF fonts through font.ttf against fontTools, and damaged CFF tables: cffload.py <cffload binary>."""
import os
import random
import struct
import subprocess
import sys
import tempfile

from fontTools.pens.areaPen import AreaPen
from fontTools.pens.boundsPen import ControlBoundsPen
from fontTools.ttLib import TTFont

FOLDER = "/usr/share/fonts/opentype/urw-base35/"
FONTS = ("NimbusSans-Regular.otf", "P052-Roman.otf", "URWBookman-DemiItalic.otf")
TEXT = "AagO8&@"
EM_PIXELS = 100
ROUNDS = 40
FLIPS = 200
# 0 = drawn, 3 = font rejected
ALLOWED_EXITS = (0, 3)


def run(binary, path):
    args = [binary, path] + ["%x" % ord(c) for c in TEXT]
    return subprocess.run(args, capture_output=True, text=True, timeout=60)


def compare(binary, path):
    font = TTFont(path)
    glyphs, names = font.getGlyphSet(), font.getBestCmap()
    scale = EM_PIXELS / font["head"].unitsPerEm
    lines = run(binary, path).stdout.split("\n")
    failed = 0
    for char, line in zip(TEXT, lines):
        name = names[ord(char)]
        bounds, area = ControlBoundsPen(glyphs), AreaPen(glyphs)
        glyphs[name].draw(bounds)
        glyphs[name].draw(area)
        _, advance, x0, y0, x1, y1, covered = (int(v) for v in line.split())
        want_area = abs(area.value) * scale * scale
        box_off = max(abs(a - b) for a, b in zip((x0, y0, x1, y1), bounds.bounds))
        if advance != glyphs[name].width or box_off > 2 or abs(covered - want_area) > 0.02 * want_area + 4:
            failed += 1
            print("DIFF", os.path.basename(path), char, line, "want", glyphs[name].width, bounds.bounds, want_area)
    return failed + (len(lines) <= len(TEXT))


def cff_range(data):
    for i in range(struct.unpack(">H", data[4:6])[0]):
        tag, _, off, length = struct.unpack(">4sIII", data[12 + i * 16:28 + i * 16])
        if tag == b"CFF ":
            return off, length
    raise ValueError("no CFF table")


def damaged(binary, path, folder, rng):
    original = open(path, "rb").read()
    off, length = cff_range(original)
    broken = os.path.join(folder, "broken.otf")
    crashed = 0
    for round_ in range(ROUNDS):
        data = bytearray(original)
        for _ in range(FLIPS):
            data[off + rng.randrange(length)] = rng.randrange(256)
        # every fourth file is also cut off inside the table
        if round_ % 4 == 0:
            data = data[:off + rng.randrange(length)]
        with open(broken, "wb") as out:
            out.write(data)
        code = run(binary, broken).returncode
        if code not in ALLOWED_EXITS:
            crashed += 1
            print("CRASH", code, os.path.basename(path), "round", round_)
    return crashed


def main():
    binary = sys.argv[1]
    paths = [FOLDER + f for f in FONTS if os.path.exists(FOLDER + f)]
    if not paths:
        print("SKIP: no CFF test fonts in", FOLDER)
        return 0
    rng = random.Random(1)
    with tempfile.TemporaryDirectory() as folder:
        differ = sum(compare(binary, p) for p in paths)
        crashed = sum(damaged(binary, p, folder, rng) for p in paths)
    print("cff: %d fonts, %d glyphs differ, %d crashes on damaged files" % (len(paths), differ, crashed))
    return 1 if differ or crashed else 0


if __name__ == "__main__":
    sys.exit(main())

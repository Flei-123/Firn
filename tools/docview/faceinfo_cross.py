#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""faceinfo_cross.py FACEINFOMAIN FONT...: font.faceinfo and the cmap lookup against fontTools.

A font the loader refuses prints no values and is counted as skipped.
"""
import subprocess
import sys

from fontTools.ttLib import TTFont

# The ranges of faceinfomain.fi.
RANGES = [(32, 127), (192, 384), (913, 1104), (128512, 128528)]
# An 'OS/2' shorter than this has no usable typographic metrics (font.faceinfo TYPO_END).
TYPO_END = 72


def expected(path):
    font = TTFont(path, fontNumber=0)
    hhea = font["hhea"]
    os2 = font["OS/2"] if "OS/2" in font else None
    usable = os2 is not None and font.reader.tables["OS/2"].length >= TYPO_END
    values = [os2.sTypoAscender if usable else hhea.ascent,
              os2.sTypoDescender if usable else hhea.descent,
              getattr(os2, "sxHeight", 0) if os2 is not None and os2.version >= 2 else 0,
              os2.xAvgCharWidth if os2 is not None else 0,
              font["head"].xMax - font["head"].xMin]
    cmap = font.getBestCmap() or {}
    for low, high in RANGES:
        values += [font.getGlyphID(cmap[cp]) if cp in cmap else 0 for cp in range(low, high)]
    return values


def main(binary, fonts):
    run = subprocess.run([binary] + fonts, capture_output=True, text=True, check=True)
    checked = skipped = wrong = 0
    for path, line in zip(fonts, run.stdout.splitlines()):
        got = [int(v) for v in line.split()[2:]]
        if not got:
            skipped += 1
            continue
        want = expected(path)
        checked += 1
        if got != want:
            wrong += 1
            bad = [i for i, (a, b) in enumerate(zip(got, want)) if a != b]
            print("DIFF %s: fields %s got %s want %s" % (path, bad[:6], [got[i] for i in bad[:6]],
                                                        [want[i] for i in bad[:6]]))
    print("fonts checked %d, skipped by the loader %d, wrong %d" % (checked, skipped, wrong))
    return 1 if wrong or not checked else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1], sys.argv[2:]))

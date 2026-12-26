#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""colorface_cross.py COLORFACEMAIN FONT: font.colr / cbdt / colorface against fontTools, glyph by glyph.

With --layers OUT SOURCE instead: writes a COLR v0 font with more layers per glyph than
colr.COLR_MAX_LAYERS from a TrueType font.
"""
import subprocess
import sys

from fontTools.colorLib.builder import buildCOLR, buildCPAL
from fontTools.ttLib import TTFont

FOREGROUND = 0xFFFF


def write_layer_font(out, source):
    font = TTFont(source)
    parts = [name for name in font.getGlyphOrder() if name.isalpha()][:40]
    font["COLR"] = buildCOLR({"A": [(parts[i % 40], i % 3) for i in range(40)],
                              "B": [(parts[i % 40], (i + 1) % 3) for i in range(64)],
                              "C": [("x", FOREGROUND), ("o", 1)]}, version=0)
    font["CPAL"] = buildCPAL([[(1, 0, 0, 1), (0, 1, 0, 0.5), (0, 0, 1, 1)]])
    font.save(out)


def layer_line(font, name, layers):
    words = ["L %d" % font.getGlyphID(name)]
    for layer in layers:
        word = "%d:%d" % (font.getGlyphID(layer.name), layer.colorID)
        if layer.colorID != FOREGROUND:
            c = font["CPAL"].palettes[0][layer.colorID]
            word += ":%d" % (c.alpha << 24 | c.blue << 16 | c.green << 8 | c.red)
        words.append(word)
    return " ".join(words)


def bitmap_lines(font):
    strikes = font["CBLC"].strikes
    best = max(range(len(strikes)), key=lambda i: strikes[i].bitmapSizeTable.ppemY)
    ppem = strikes[best].bitmapSizeTable.ppemY
    lines = []
    for name, glyph in font["CBDT"].strikeData[best].items():
        glyph.ensureDecompiled()
        m = glyph.metrics
        bx = m.BearingX if hasattr(m, "BearingX") else m.horiBearingX
        by = m.BearingY if hasattr(m, "BearingY") else m.horiBearingY
        adv = m.Advance if hasattr(m, "Advance") else m.horiAdvance
        lines.append("B %d %d %d %d %d %d %d %d" % (font.getGlyphID(name), m.width, m.height, bx, by, adv,
                                                     len(glyph.imageData), ppem))
    return lines


def expected(path):
    font = TTFont(path)
    lines = []
    if "COLR" in font and "CPAL" in font:
        lines += [layer_line(font, name, layers) for name, layers in font["COLR"].ColorLayers.items() if layers]
    if "CBDT" in font:
        lines += bitmap_lines(font)
    return sorted(lines)


def main(binary, path):
    run = subprocess.run([binary, path], capture_output=True, text=True, check=True)
    got = sorted(run.stdout.splitlines())
    want = expected(path)
    missing = sorted(set(want) - set(got))
    extra = sorted(set(got) - set(want))
    for line in (missing[:3] + extra[:3]):
        print(("missing " if line in missing else "extra ") + line[:120])
    print("colour glyph records %d, wrong %d" % (len(want), len(missing) + len(extra)))
    return 1 if missing or extra or not want else 0


if __name__ == "__main__":
    if sys.argv[1] == "--layers":
        write_layer_font(sys.argv[2], sys.argv[3])
    else:
        sys.exit(main(sys.argv[1], sys.argv[2]))

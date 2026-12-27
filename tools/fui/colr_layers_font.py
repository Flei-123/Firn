#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
# Writes a test font whose glyph "A" has 40 COLR layers: 39 red ones and a green one on top.
#     colr_layers_font.py <DejaVuSans.ttf> <out.ttf>
import sys

from fontTools.colorLib.builder import buildCOLR, buildCPAL
from fontTools.ttLib import TTFont

LAYERS = 40

font = TTFont(sys.argv[1])
cmap = font.getBestCmap()
base, top = cmap[ord("A")], cmap[ord("-")]
layers = [(base, 0)] * (LAYERS - 1) + [(top, 1)]
font["COLR"] = buildCOLR({base: layers}, version=0)
font["CPAL"] = buildCPAL([[(1.0, 0.0, 0.0, 1.0), (0.0, 1.0, 0.0, 1.0)]])
font.save(sys.argv[2])

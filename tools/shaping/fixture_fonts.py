#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Tiny fonts for cases no installed font shows. Built for runshape_cross.py.

old_myanmar: a Myanmar font without the `mym2` model, like Unifont: its medial ra overhangs the glyph before it in
the text, so a shaper that reorders it moves it out of its syllable.
many_lookups: a Devanagari font whose `mark` lookup stands behind a hundred `abvm` lookups, like Noto Sans Bengali:
a shaper with a small lookup table loses the attachment."""

from fontTools.feaLib.builder import addOpenTypeFeaturesFromString
from fontTools.fontBuilder import FontBuilder
from fontTools.pens.ttGlyphPen import TTGlyphPen

FILLER_LOOKUPS = 100


def box(left):
    pen = TTGlyphPen(None)
    pen.moveTo((left, 0))
    pen.lineTo((left, 500))
    pen.lineTo((left + 400, 500))
    pen.closePath()
    return pen.glyph()


# glyphs: name -> (code point, advance, left edge of its box)
def build(path, glyphs, features):
    glyphs = {".notdef": (None, 600, 0), "dummy": (None, 0, 0), **glyphs}
    font = FontBuilder(1000, isTTF=True)
    font.setupGlyphOrder(list(glyphs))
    font.setupCharacterMap({cp: name for name, (cp, _, _) in glyphs.items() if cp})
    font.setupGlyf({name: box(left) for name, (_, _, left) in glyphs.items()})
    font.setupHorizontalMetrics({name: (adv, left) for name, (_, adv, left) in glyphs.items()})
    font.setupHorizontalHeader(ascent=800, descent=-200)
    font.setupNameTable({"familyName": "ShapingTest", "styleName": "Regular"})
    font.setupOS2()
    font.setupPost()
    addOpenTypeFeaturesFromString(font.font, features)
    font.save(path)


def old_myanmar(path):
    glyphs = {"ma": (0x1019, 600, 50), "medialra": (0x103C, 0, -450)}
    build(path, glyphs, "languagesystem DFLT dflt; feature ccmp { sub dummy by ma; } ccmp;")


def many_lookups(path):
    glyphs = {"ka": (0x0915, 600, 50), "anusvara": (0x0902, 0, -300)}
    filler = "".join("lookup f%d { pos dummy 1; } f%d; " % (i, i) for i in range(FILLER_LOOKUPS))
    features = (
        "languagesystem DFLT dflt; languagesystem dev2 dflt; markClass anusvara <anchor -100 500> @top; "
        "feature ccmp { sub dummy by ka; } ccmp; feature abvm { %s} abvm; "
        "feature mark { pos base ka <anchor 250 700> mark @top; } mark;" % filler
    )
    build(path, glyphs, features)

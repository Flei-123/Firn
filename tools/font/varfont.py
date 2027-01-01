#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Variable fonts through font.ttf against fontTools.

A variable font is built from masters with fontTools.varLib (gvar with inferred
deltas, avar, HVAR, MVAR, GPOS pair and single deltas, composite glyphs, an
rvrn substitution). At several points of the design space the driver must say
the same about the variable font as about the static instance that
fontTools.varLib.instancer cuts out of it.

usage: varfont.py <varfont_main binary>
"""
import io
import subprocess
import sys
import tempfile
from pathlib import Path

from fontTools.designspaceLib import (AxisDescriptor, DesignSpaceDocument, RuleDescriptor,
                                      SourceDescriptor)
from fontTools.feaLib.builder import addOpenTypeFeaturesFromString
from fontTools.fontBuilder import FontBuilder
from fontTools.pens.ttGlyphPen import TTGlyphPen
from fontTools.ttLib import TTFont
from fontTools.varLib import build
from fontTools.varLib.instancer import instantiateVariableFont

ORDER = [".notdef", "space", "A", "B", "C", "D", "E", "F", "E.alt"]
CMAP = {32: "space", 65: "A", 66: "B", 67: "C", 68: "D", 69: "E", 70: "F"}
# (weight, width) of the masters; 700 gives intermediate regions.
MASTERS = [(400, 100), (100, 100), (900, 100), (700, 100), (400, 150), (900, 150)]
# Points of the design space to compare, "x" = the axis stays at its default.
# font.ttf normalises in 16.16 and then rounds to 2.14, as the specification
# words it; fontTools does it in floating point. Where the two land one 2.14 step
# apart on a .5 delta (wght=650 is such a point) they may round differently.
INSTANCES = [(400, 100), (100, 100), (900, 100), (700, 100), (550, 100), (820, 100),
             (400, 150), (900, 150), (640, 125), (250, 140), ("x", 130), (900, "x")]


def outlines(weight, width):
    """The glyphs of one master; every number moves differently with the axes."""
    w = (weight - 400) / 100.0
    x = width / 100.0

    def draw(name):
        pen = TTGlyphPen({n: None for n in ORDER})
        if name == "A":
            pen.moveTo((int(50 * x), 0))
            pen.lineTo((int(300 * x), int(700 + 9 * w)))
            pen.lineTo((int(550 * x + 11 * w), 0))
            pen.closePath()
            pen.moveTo((int(220 * x), int(200 - 5 * w)))
            pen.lineTo((int(380 * x), int(200 - 5 * w)))
            pen.lineTo((int(300 * x), int(420 + 7 * w)))
            pen.closePath()
        elif name == "B":
            # many points of which only some move by themselves: varLib drops
            # the inferable deltas, which is what exercises the inference
            pen.moveTo((int(80 * x), 0))
            for i in range(1, 8):
                pen.lineTo((int(80 * x), i * 90))
            pen.qCurveTo((int(400 * x + 20 * w), 720), (int(520 * x + 30 * w), 500),
                         (int(420 * x + 14 * w), 360))
            pen.qCurveTo((int(600 * x + 40 * w), 200), (int(400 * x + 20 * w), 0))
            pen.closePath()
            pen.qCurveTo((int(200 * x), int(150 + 4 * w)), (int(300 * x + 6 * w), int(250 + 8 * w)),
                         (int(200 * x), int(350 + 4 * w)), (int(130 * x - 3 * w), int(250)), None)
            pen.closePath()
        elif name in ("E", "F", "E.alt"):
            top = {"E": 600, "F": 500, "E.alt": 300}[name]
            pen.moveTo((60, 0))
            pen.lineTo((60, int(top + 6 * w)))
            pen.lineTo((int(160 * x + 25 * w), int(top + 6 * w)))
            pen.lineTo((int(160 * x + 25 * w), 0))
            pen.closePath()
        return pen.glyph()

    def composite(name):
        pen = TTGlyphPen({n: None for n in ORDER})
        if name == "C":
            pen.addComponent("A", (1, 0, 0, 1, 0, 0))
            pen.addComponent("E", (1, 0, 0, 1, int(420 * x + 17 * w), int(13 * w)))
        else:
            pen.addComponent("F", (0.5, 0, 0, 0.75, int(30 + 8 * w), 40))
            pen.addComponent("B", (1, 0, 0, 1, int(300 * x), int(-6 * w)))
        return pen.glyph()

    glyphs = {name: draw(name) for name in ORDER if name not in ("C", "D")}
    glyphs["C"] = composite("C")
    glyphs["D"] = composite("D")
    return glyphs


def master(weight, width):
    w = (weight - 400) // 100
    extra = (width - 100) // 2
    fb = FontBuilder(1000, isTTF=True)
    fb.setupGlyphOrder(ORDER)
    fb.setupCharacterMap(CMAP)
    fb.setupGlyf(outlines(weight, width))
    glyf = fb.font["glyf"]
    metrics = {}
    for i, name in enumerate(ORDER):
        glyph = glyf[name]
        glyph.recalcBounds(glyf)
        metrics[name] = (400 + 40 * i + 7 * i * w + extra, getattr(glyph, "xMin", 0))
    fb.setupHorizontalMetrics(metrics)
    ascent, descent, gap = 800 + 6 * w, -200 - 3 * w, 90 + 2 * w
    fb.setupHorizontalHeader(ascent=ascent, descent=descent, lineGap=gap)
    fb.setupOS2(sTypoAscender=ascent, sTypoDescender=descent, sTypoLineGap=gap,
                usWinAscent=1000, usWinDescent=300)
    fb.setupNameTable({"familyName": "FirnVar", "styleName": "Regular"})
    fb.setupPost()
    addOpenTypeFeaturesFromString(fb.font, f"""
        languagesystem DFLT dflt;
        feature kern {{
            pos A B {-60 - 9 * w - extra};
            pos B A {-30 + 5 * w};
            pos C E {-10 - 2 * w};
        }} kern;
        feature kern {{
            pos D <{12 + 3 * w} 0 {24 + 5 * w} 0>;
        }} kern;
    """)
    return fb.font


def designspace():
    doc = DesignSpaceDocument()
    weight = AxisDescriptor(tag="wght", name="Weight", minimum=100, default=400, maximum=900)
    # a bent axis: gives an avar table
    weight.map = [(100, 100), (400, 400), (700, 760), (900, 900)]
    width = AxisDescriptor(tag="wdth", name="Width", minimum=100, default=100, maximum=150)
    doc.addAxis(weight)
    doc.addAxis(width)
    design = {100: 100, 400: 400, 700: 760, 900: 900}
    for wght, wdth in MASTERS:
        source = SourceDescriptor()
        source.font = master(wght, wdth)
        source.location = {"Weight": design[wght], "Width": wdth}
        doc.addSource(source)
    doc.addRule(RuleDescriptor(name="heavy", subs=[("E", "E.alt")],
                               conditionSets=[[{"name": "Weight", "minimum": 800, "maximum": 900}]]))
    return doc


def run(binary, path, wght, wdth):
    out = subprocess.run([binary, str(path), str(wght), str(wdth), "x"], capture_output=True,
                         text=True, timeout=60)
    if out.returncode != 0:
        raise SystemExit(f"  FAIL driver exit {out.returncode} on {path.name} {wght} {wdth}")
    return [line.split() for line in out.stdout.splitlines()]


def static_instance(data, wght, wdth, path):
    location = {"wght": 400 if wght == "x" else wght, "wdth": 100 if wdth == "x" else wdth}
    font = instantiateVariableFont(TTFont(io.BytesIO(data)), location)
    font.save(path)
    os2 = font["OS/2"]
    return [str(os2.sTypoAscender), str(-os2.sTypoDescender), str(os2.sTypoLineGap)]


def compare(binary, work, name, data):
    variable = work / f"{name}.ttf"
    variable.write_bytes(data)
    failures = 0
    for wght, wdth in INSTANCES:
        static = work / f"{name}-{wght}-{wdth}.ttf"
        metrics = static_instance(data, wght, wdth, static)
        got = run(binary, variable, wght, wdth)
        want = run(binary, static, "x", "x")
        if got[0] != ["V", "1"] or want[0] != ["V", "0"]:
            raise SystemExit(f"  FAIL variability of {name}: {got[0]} {want[0]}")
        want[1] = ["M"] + metrics
        # the designspace rule: E becomes E.alt from weight 800 on
        heavy = wght != "x" and wght >= 800
        substituted = ORDER.index("E.alt" if heavy else "E")
        want = [["C", "69", str(substituted)] if line[:2] == ["C", "69"] else line for line in want]
        differing = [(g, w) for g, w in zip(got[1:], want[1:]) if g != w]
        if differing or len(got) != len(want):
            failures += 1
            print(f"  FAIL {name} wght={wght} wdth={wdth}: {len(differing)} lines differ "
                  f"({len(got)}/{len(want)}), first: {differing[:3]}")
    return failures


def without(data, table):
    font = TTFont(io.BytesIO(data))
    del font[table]
    out = io.BytesIO()
    font.save(out)
    return out.getvalue()


def main():
    binary = sys.argv[1]
    font, _, _ = build(designspace())
    out = io.BytesIO()
    font.save(out)
    data = out.getvalue()
    needed = {"fvar", "avar", "gvar", "HVAR", "MVAR", "GDEF", "GPOS", "GSUB"}
    missing = needed - set(TTFont(io.BytesIO(data)).keys())
    if missing:
        raise SystemExit(f"  FAIL the fixture lacks {sorted(missing)}")
    with tempfile.TemporaryDirectory() as tmp:
        work = Path(tmp)
        failures = compare(binary, work, "hvar", data)
        # without HVAR the advances come from the phantom points of gvar
        failures += compare(binary, work, "phantom", without(data, "HVAR"))
    if failures:
        raise SystemExit(1)
    print(f"  OK    variable font: {len(INSTANCES)} instances, with and without HVAR, equal fontTools")


main()

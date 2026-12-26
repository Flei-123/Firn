#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""layout_select_check.py LAYOUTMAIN -- script, language, `dist`, FeatureVariations and the `kern` table rule of
lib/font against HarfBuzz, on a font built here (system fonts have next to none of these cases)."""
import io
import subprocess
import sys
import tempfile

import uharfbuzz as hb
from fontTools.fontBuilder import FontBuilder
from fontTools.feaLib.builder import addOpenTypeFeaturesFromString
from fontTools.ttLib.tables import otTables
from fontTools.pens.ttGlyphPen import TTGlyphPen
from fontTools.ttLib import newTable
from fontTools.ttLib.tables._k_e_r_n import KernTable_format_0
from fontTools.varLib.featureVars import addFeatureVariations

from layout_cross import tag

GLYPHS = [".notdef", "A", "V", "a", "b", "a.sc", "b.sc", "a.alt", "ka", "kha"]
CMAP = {65: "A", 86: "V", 97: "a", 98: "b", 0x915: "ka", 0x916: "kha"}
FEATURES = """
languagesystem DFLT dflt;
languagesystem latn dflt;
languagesystem latn TRK;
languagesystem dev2 dflt;
feature smcp {
    sub a by a.sc;
    script latn; language TRK; sub b by b.sc;
} smcp;
feature kern {
    script latn; pos A V -80;
    language TRK exclude_dflt; pos A V -20;
} kern;
feature dist {
    script dev2; pos ka kha -30;
} dist;
"""
# the legacy table disagrees on purpose: GPOS `kern` must win over it where the script has one
KERN_TABLE = {("A", "V"): -10}
HALF = 8192  # 0.5 in F2Dot14
PADDING_FEATURES = 600


def pad_features(font, count):
    """Put `count` empty features in front: large families index far beyond the first few hundred."""
    for tag_name in ("GSUB", "GPOS"):
        table = font[tag_name].table
        records = table.FeatureList.FeatureRecord
        dummies = []
        for _ in range(count):
            record = otTables.FeatureRecord()
            record.FeatureTag, record.Feature = "aaaa", otTables.Feature()
            record.Feature.FeatureParams, record.Feature.LookupListIndex, record.Feature.LookupCount = None, [], 0
            dummies.append(record)
        records[:0] = dummies
        table.FeatureList.FeatureCount = len(records)
        for script in table.ScriptList.ScriptRecord:
            for system in [script.Script.DefaultLangSys] + [r.LangSys for r in script.Script.LangSysRecord]:
                if system:
                    system.FeatureIndex = [i + count for i in system.FeatureIndex]
        variations = getattr(table, "FeatureVariations", None)
        for variation in variations.FeatureVariationRecord if variations else []:
            for substitution in variation.FeatureTableSubstitution.SubstitutionRecord:
                substitution.FeatureIndex += count


def build():
    fb = FontBuilder(1000, isTTF=True)
    fb.setupGlyphOrder(GLYPHS)
    fb.setupCharacterMap(CMAP)
    fb.setupGlyf({name: TTGlyphPen(None).glyph() for name in GLYPHS})
    fb.setupHorizontalMetrics({name: (500, 0) for name in GLYPHS})
    fb.setupHorizontalHeader(ascent=800, descent=-200)
    fb.setupNameTable({"familyName": "LayoutSelect", "styleName": "Regular"})
    fb.setupOS2()
    fb.setupPost()
    fb.setupFvar([("wght", 400, 400, 900, "Weight")], [])
    addOpenTypeFeaturesFromString(fb.font, FEATURES)
    addFeatureVariations(fb.font, [([{"wght": (0.5, 1.0)}], {"a": "a.alt"})], featureTag="rvrn")
    kern = fb.font["kern"] = newTable("kern")
    kern.version = 0
    sub = KernTable_format_0(apple=False)
    sub.coverage, sub.format, sub.kernTable = 1, 0, KERN_TABLE
    kern.kernTables = [sub]
    pad_features(fb.font, PADDING_FEATURES)
    out = io.BytesIO()
    fb.font.save(out)
    return out.getvalue()


def shape(font, text, script, language, features):
    buf = hb.Buffer()
    buf.add_str(text)
    buf.direction, buf.script = "ltr", script
    if language:
        buf.language = language
    hb.shape(font, buf, features)
    return [i.codepoint for i in buf.glyph_infos], [p.x_advance for p in buf.glyph_positions]


def cases(font):
    """(label, command, expected) in an order where command 7 and 1 set the state for what follows."""
    gid = GLYPHS.index
    for language, lang_tag in ((None, 0), ("tr", tag("TRK "))):
        for coord in (0, HALF):
            font.set_variations({"wght": 400 + coord / 16384 * 500})
            yield "state", (7, lang_tag, coord), 0
            # Greek has no script table: both sides fall back the same way
            for script, ot, text, names in (("Latn", "latn", "AV", ("A", "V")), ("Grek", "grek", "AV", ("A", "V")),
                                            ("Deva", "dev2", "\u0915\u0916", ("ka", "kha"))):
                yield "state", (1, tag(ot)), 0
                # the sum: HarfBuzz splits a legacy `kern` value over both glyphs
                total = sum(shape(font, text, script, language, {})[1]) - 1000
                yield "kern %s %s" % (ot, language), (2, gid(names[0]), gid(names[1])), total
            for name in ("a", "b"):
                want = shape(font, name, "Latn", language, {"smcp": True})[0][0]
                # HarfBuzz applies rvrn on top of the asked feature
                if want != gid("a.alt"):
                    yield "smcp %s %s %d" % (name, language, coord), (3, tag("latn"), tag("smcp"), gid(name)), want
            want = shape(font, "a", "Latn", language, {})[0][0]
            yield "rvrn %s %d" % (language, coord), (3, tag("latn"), tag("rvrn"), gid("a")), want
            yield "substituted rvrn %s %d" % (language, coord), (9, tag("rvrn"), gid("a")), want


def main():
    blob = build()
    asked = list(cases(hb.Font(hb.Face(blob))))
    with tempfile.TemporaryDirectory(prefix="layoutsel-") as work:
        with open(work + "/font.ttf", "wb") as out:
            out.write(blob)
        with open(work + "/commands", "w") as out:
            out.write("".join(" ".join(map(str, c[1])) + "\n" for c in asked))
        done = subprocess.run([sys.argv[1], work + "/font.ttf", work + "/commands"], capture_output=True, timeout=30)
    lines = done.stdout.decode("latin-1").split("\n")
    wrong = [(label, want, got.strip()) for (label, _, want), got in zip(asked, lines)
             if label != "state" and got.strip() != str(want)]
    for failure in wrong:
        print("DIFF %s: HarfBuzz %s, lib/font %s" % failure)
    if done.returncode != 0 or len(lines) <= len(asked) - 1:
        wrong.append(("no answer", 0, done.returncode))
        print("FAIL exit", done.returncode)
    print("selection checks %d wrong %d" % (sum(c[0] != "state" for c in asked), len(wrong)))
    sys.exit(1 if wrong else 0)


if __name__ == "__main__":
    main()

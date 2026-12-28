#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Glyph ids and positions of fui.runshape against HarfBuzz (installed fonts)."""
import os
import subprocess
import tempfile
import sys

import uharfbuzz as hb

import fixture_fonts
import syllabic_cases

DEJAVU = "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf"
FREESERIF = "/usr/share/fonts/truetype/freefont/FreeSerif.ttf"

# (font, OpenType script, rtl, word)
CASES = [
    (DEJAVU, "arab", True, "بسم"),
    (DEJAVU, "arab", True, "لا"),
    (DEJAVU, "arab", True, "سلام"),
    (DEJAVU, "arab", True, "العربية"),
    (DEJAVU, "arab", True, "مرحبا"),
    (DEJAVU, "arab", True, "الأبجدية"),
    (DEJAVU, "arab", True, "بَ"),
    (DEJAVU, "arab", True, "كِتَابٌ"),
    (DEJAVU, "arab", True, "مُحَمَّد"),
    (DEJAVU, "hebr", True, "שלום"),
    (DEJAVU, "hebr", True, "שָׁלוֹם"),
    (DEJAVU, "hebr", True, "עִבְרִית"),
    (FREESERIF, "thai", False, "ภาษาไทย"),
    (FREESERIF, "thai", False, "ที่นี่"),
    (FREESERIF, "thai", False, "ปู่ป้า"),
    (FREESERIF, "thai", False, "น้ำ"),
    (FREESERIF, "thai", False, "กำ"),
]

# Words that deviate for a known reason; they must stay different-or-equal
# only here, every other word has to match exactly.
KNOWN = {
    "שָׁלוֹם": "HarfBuzz leaves the second mark of a shin stack unattached",
}


def harfbuzz(path, rtl, word):
    font = hb.Font(hb.Face(hb.Blob.from_file_path(path)))
    buf = hb.Buffer()
    buf.add_str(word)
    buf.guess_segment_properties()
    buf.direction = "rtl" if rtl else "ltr"
    hb.shape(font, buf)
    pen, out = 0, []
    for info, pos in zip(buf.glyph_infos, buf.glyph_positions):
        out.append((info.codepoint, pen + pos.x_offset, pos.y_offset))
        pen += pos.x_advance
    return out, pen


def ours(binary, path, script, rtl, word):
    args = [binary, path, script, "1" if rtl else "0"] + ["%x" % ord(c) for c in word]
    lines = subprocess.run(args, capture_output=True, text=True, check=True).stdout.split("\n")
    lines = [line for line in lines if line]
    width = int(lines.pop().split()[1])
    return [tuple(int(v) for v in line.split()) for line in lines], width


def main():
    binary, failed, run = sys.argv[1], 0, 0
    missing = set()
    fixtures = tempfile.TemporaryDirectory()
    old_myanmar = os.path.join(fixtures.name, "oldmymr.ttf")
    many_lookups = os.path.join(fixtures.name, "manylookups.ttf")
    fixture_fonts.old_myanmar(old_myanmar)
    fixture_fonts.many_lookups(many_lookups)
    extra = [(old_myanmar, "mymr", False, "\u1019\u103c"), (many_lookups, "deva", False, "\u0915\u0902")]
    for path, script, rtl, word in CASES + extra + list(syllabic_cases.cases()):
        if not os.path.exists(path):
            if path not in missing:
                print("SKIP (no font):", path)
                missing.add(path)
            continue
        run += 1
        want, want_width = harfbuzz(path, rtl, word)
        got, got_width = ours(binary, path, script, rtl, word)
        # Mark order inside a cluster is free: compare the placed glyphs as a set.
        if word in KNOWN or (os.path.basename(path), word) in syllabic_cases.KNOWN:
            continue
        if sorted(want) != sorted(got) or want_width != got_width:
            failed += 1
            print("DIFF", script, word, "\n  hb  ", want_width, sorted(want), "\n  ours", got_width, sorted(got))
    print("runshape vs HarfBuzz: %d words, %d differ" % (run, failed))
    return 1 if failed or not run else 0


if __name__ == "__main__":
    sys.exit(main())

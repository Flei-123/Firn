#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Prepares the fonts a web page downloads: webfonts.py OUTDIR FONT.ttf...

Writes OUTDIR/<name>.ttf.gz per font; demos/webdemo/firn.js inflates it.
Every character, glyph outline, advance and layout rule stays. Only what fUi
never reads goes: TrueType hinting, PostScript glyph names, editor tables and
translated name records.
"""
import gzip
import io
import os
import sys

from fontTools import subset
from fontTools.ttLib import TTFont

# Copyright, family, trademark and licence records: the font licences require
# the notices to travel with every copy.
KEPT_NAME_IDS = [0, 1, 2, 3, 4, 6, 7, 13, 14]
EDITOR_TABLES = ["FFTM"]


def subset_options():
    options = subset.Options()
    options.glyphs = "*"
    options.layout_features = "*"
    options.name_IDs = KEPT_NAME_IDS
    options.hinting = False
    options.legacy_kern = True
    # Off by default in fontTools: a missing character would paint as nothing.
    options.notdef_outline = True
    # Same input, same bytes: caches and size budgets stay stable.
    options.recalc_timestamp = False
    options.drop_tables += EDITOR_TABLES
    return options


def slim_font(path):
    options = subset_options()
    font = TTFont(path, recalcTimestamp=False)
    subsetter = subset.Subsetter(options)
    subsetter.populate(glyphs=font.getGlyphOrder())
    subsetter.subset(font)
    out = io.BytesIO()
    font.save(out)
    return out.getvalue()


def main(argv):
    if len(argv) < 3:
        print("usage: webfonts.py OUTDIR FONT.ttf...", file=sys.stderr)
        return 2
    out_dir = argv[1]
    for path in argv[2:]:
        target = os.path.join(out_dir, os.path.basename(path) + ".gz")
        with open(target, "wb") as handle:
            handle.write(gzip.compress(slim_font(path), compresslevel=9, mtime=0))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))

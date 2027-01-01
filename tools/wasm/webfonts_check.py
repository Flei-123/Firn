#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Gate for webfonts.py: webfonts_check.py SITE ORIGINAL.ttf...

Red when a font of the page lost a character, changed an advance, an outline,
a layout table or its legal notices.
"""
import gzip
import io
import os
import sys

from fontTools.ttLib import TTFont

LEGAL_NAME_IDS = [0, 13]
LAYOUT_TABLES = ["GDEF", "GPOS", "GSUB", "kern"]


def advances(font):
    return [font["hmtx"][name][0] for name in font.getGlyphOrder()]


def character_map(font):
    return {code: font.getGlyphID(name) for code, name in font.getBestCmap().items()}


def layout_tables(font):
    return {tag: tag in font for tag in LAYOUT_TABLES}


def differences(original, slim):
    found = []
    if character_map(original) != character_map(slim):
        found.append("character map")
    if advances(original) != advances(slim):
        found.append("advances")
    if decomposed(original) != decomposed(slim):
        found.append("outlines")
    if layout_tables(original) != layout_tables(slim):
        found.append("layout tables")
    for name_id in LEGAL_NAME_IDS:
        before = original["name"].getDebugName(name_id)
        if before != slim["name"].getDebugName(name_id):
            found.append("name record %d" % name_id)
    return found


def decomposed(font):
    if "glyf" not in font:
        return []
    table = font["glyf"]
    result = []
    for name in font.getGlyphOrder():
        coordinates, ends, flags = table[name].getCoordinates(table)
        result.append((list(coordinates), list(ends), [flag & 1 for flag in flags]))
    return result


def main(argv):
    site = argv[1]
    failed = 0
    for path in argv[2:]:
        name = os.path.basename(path)
        with open(os.path.join(site, name + ".gz"), "rb") as handle:
            slim = TTFont(io.BytesIO(gzip.decompress(handle.read())))
        found = differences(TTFont(path), slim)
        failed += bool(found)
        print("%-6s %s %s" % ("FAILED" if found else "OK", name, ", ".join(found)))
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))

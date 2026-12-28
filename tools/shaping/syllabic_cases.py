#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Fonts and known deviations of the syllabic words in words.py."""
import os

from words import WORDS

FREESERIF = "/usr/share/fonts/truetype/freefont/FreeSerif.ttf"
# Optional folder with NotoSans<Script>-Regular.ttf; no system font shapes Telugu, Kannada, Khmer or Myanmar.
NOTO_DIR = os.environ.get("SHAPING_FONT_DIR", "/usr/share/fonts/truetype/noto")
NOTO_NAMES = {
    "deva": "Devanagari", "beng": "Bengali", "guru": "Gurmukhi", "gujr": "Gujarati", "orya": "Oriya", "taml": "Tamil",
    "telu": "Telugu", "knda": "Kannada", "mlym": "Malayalam", "sinh": "Sinhala", "khmr": "Khmer", "mymr": "Myanmar",
}
NOT_IN_FREESERIF = ("telu", "knda", "khmr", "mymr")

# (font file, word) -> why it differs from HarfBuzz
KNOWN = {
    ("NotoSansTelugu-Regular.ttf", "రాష్ట్రం"): "contextual GPOS (dist) is not read by font.gpos",
    ("NotoSansTelugu-Regular.ttf", "కృష్ణ"): "contextual GPOS (dist) is not read by font.gpos",
    ("FreeSerif.ttf", "वर्णों"): "HarfBuzz leaves the anusvara after a reph unattached, the font's mkmk attaches it",
}


def cases():
    for script, text in WORDS.items():
        paths = [os.path.join(NOTO_DIR, "NotoSans%s-Regular.ttf" % NOTO_NAMES[script])]
        if script not in NOT_IN_FREESERIF:
            paths.append(FREESERIF)
        for path in paths:
            for word in text.split():
                yield path, script, False, word

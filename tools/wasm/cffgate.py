#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Writes the probe programs of cffgate.sh: a tiny CFF font as bytes, with and without cff_enable."""
import io
import sys

from fontTools.fontBuilder import FontBuilder
from fontTools.pens.t2CharStringPen import T2CharStringPen


def square():
    pen = T2CharStringPen(600, None)
    pen.moveTo((100, 0))
    pen.lineTo((500, 0))
    pen.lineTo((500, 700))
    pen.lineTo((100, 700))
    pen.closePath()
    return pen.getCharString()


def cff_font():
    fb = FontBuilder(1000, isTTF=False)
    order = [".notdef", "A"]
    fb.setupGlyphOrder(order)
    fb.setupCharacterMap({65: "A"})
    fb.setupCFF("Probe", {}, {name: square() for name in order}, {})
    fb.setupHorizontalMetrics({name: (600, 100) for name in order})
    fb.setupHorizontalHeader(ascent=800, descent=-200)
    fb.setupOS2(sTypoAscender=800, sTypoDescender=-200, usWinAscent=800, usWinDescent=200)
    fb.setupNameTable({"familyName": "Probe", "styleName": "Regular"})
    fb.setupPost()
    out = io.BytesIO()
    fb.save(out)
    return out.getvalue()


PROBE = """profile app
import std.io
import font.ttf
{imports}
static mut FONT: [u8; {size}] = [{bytes}]

fn main() -> i32 {{
{enable}    var f: ttf.Font = ttf.font_new()
    var open: bool = false
    unsafe {{ open = ttf.font_init(&f, &FONT[0], {size}) }}
    if !open {{
        io.print_line("refused")
        return 0
    }}
    var x0: i32 = 0
    var y0: i32 = 0
    var x1: i32 = 0
    var y1: i32 = 0
    if ttf.font_glyph_bbox(&f, ttf.font_glyph_for(&f, 65), &x0, &y0, &x1, &y1) && x1 > x0 && y1 > y0 {{
        io.print_line("ink")
    }} else {{
        io.print_line("blank")
    }}
    return 0
}}
"""


def main():
    folder = sys.argv[1]
    data = cff_font()
    body = ", ".join(str(b) for b in data)
    for name, imports, enable in (("plain", "", ""), ("enabled", "import font.cffenable\n", "    cffenable.cff_enable()\n")):
        with open(f"{folder}/{name}.fi", "w") as out:
            out.write(PROBE.format(imports=imports, enable=enable, size=len(data), bytes=body))


if __name__ == "__main__":
    main()

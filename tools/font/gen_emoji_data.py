#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
# tools/font/gen_emoji_data.py -- writes lib/font/emoji_data.fi.
#
# Input: emoji-data.txt of the Unicode Character Database (Unicode 16.0,
# https://www.unicode.org/Public/16.0.0/ucd/emoji/emoji-data.txt).
# Output: two range tables as Firn functions:
#   emoji_presentation(cp)  Emoji_Presentation=Yes -- drawn from the colour
#                           emoji font even when the text font has a glyph
#                           (what Chromium does; VS16 is handled by the caller)
#   default_ignorable(cp)   Default_Ignorable_Code_Point (hand list below,
#                           from DerivedCoreProperties.txt 16.0) -- no glyph,
#                           no advance; before, they drew `.notdef` boxes
#                           (VS16 after a heart, ZWJ in a family emoji)
import sys, hashlib

src = sys.argv[1] if len(sys.argv) > 1 else '/dev/shm/emoji-data.txt'
out = sys.argv[2] if len(sys.argv) > 2 else 'lib/font/emoji_data.fi'
raw = open(src, 'rb').read()
sha = hashlib.sha256(raw).hexdigest()[:32]

ranges = []
for line in raw.decode('utf-8').splitlines():
    line = line.split('#', 1)[0].strip()
    if not line:
        continue
    cps, prop = [x.strip() for x in line.split(';')]
    if prop != 'Emoji_Presentation':
        continue
    if '..' in cps:
        a, b = cps.split('..')
    else:
        a = b = cps
    ranges.append((int(a, 16), int(b, 16)))
ranges.sort()
merged = []
for a, b in ranges:
    if merged and a <= merged[-1][1] + 1:
        merged[-1] = (merged[-1][0], max(b, merged[-1][1]))
    else:
        merged.append((a, b))

# Default_Ignorable_Code_Point, Unicode 16.0 (DerivedCoreProperties.txt).
ign = [(0x00AD, 0x00AD), (0x034F, 0x034F), (0x061C, 0x061C),
       (0x115F, 0x1160), (0x17B4, 0x17B5), (0x180B, 0x180F),
       (0x200B, 0x200F), (0x202A, 0x202E), (0x2060, 0x206F),
       (0x3164, 0x3164), (0xFE00, 0xFE0F), (0xFEFF, 0xFEFF),
       (0xFFA0, 0xFFA0), (0xFFF0, 0xFFF8), (0x1BCA0, 0x1BCA3),
       (0x1D173, 0x1D17A), (0xE0000, 0xE0FFF)]

def table(name, rs):
    lo = ', '.join(f'{a} as u32' for a, _ in rs)
    hi = ', '.join(f'{b} as u32' for _, b in rs)
    n = len(rs)
    return f'''#[no_gc]
fn {name}(cp: u32) -> bool {{
    // The bounds first, as literals: most text is Latin and must not
    // pay for building the two tables below.
    if cp < {rs[0][0]} as u32 || cp > {rs[-1][1]} as u32 {{
        return false
    }}
    var lo: [u32; {n}] = [{lo}]
    var hi: [u32; {n}] = [{hi}]
    var a: i64 = 0
    var b: i64 = {n - 1}
    while a <= b {{
        let m: i64 = (a + b) / 2
        if cp < lo[m as usize] {{
            b = m - 1
        }} else if cp > hi[m as usize] {{
            a = m + 1
        }} else {{
            return true
        }}
    }}
    return false
}}
'''

text = f'''// SPDX-License-Identifier: MPL-2.0
// lib/font/emoji_data.fi -- GENERATED, do not edit by hand.
//
// Written by tools/font/gen_emoji_data.py from emoji-data.txt of the
// Unicode Character Database 16.0 (sha256 {sha}...).
//
// emoji_presentation: {len(merged)} ranges of Emoji_Presentation=Yes. Such a
//   character is drawn from the colour emoji face even if the text face
//   has a glyph for it -- the rule Chromium follows.
// default_ignorable: {len(ign)} ranges of Default_Ignorable_Code_Point. They
//   have no glyph and no advance (VS16, ZWJ, ZWSP, soft hyphen, tags).

export {{ emoji_presentation, default_ignorable, regional_indicator }}

{table('emoji_presentation', merged)}
{table('default_ignorable', ign)}
#[no_gc]
fn regional_indicator(cp: u32) -> bool {{
    return cp >= 0x1F1E6 as u32 && cp <= 0x1F1FF as u32
}}
'''
open(out, 'w', encoding='utf-8').write(text)
print(out, len(merged), 'emoji ranges,', len(ign), 'ignorable ranges')

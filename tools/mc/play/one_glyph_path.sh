#!/usr/bin/env bash
# tools/mc/play/one_glyph_path.sh -- only lib/mc/font reads font pictures and keeps glyph widths. Fails when a second text
# path comes back (an own font sheet, or a width table of the ascii page).
set -u
cd "$(dirname "$0")/../../.."
found=$(grep -rnE 'textures/font/|font/ascii\.png|fontmap_glyph|vfont_|gfont_' lib/mc demos/mcplay --include='*.fi' | grep -v '^lib/mc/font/')
if [ -n "$found" ]; then
    echo "$found"
    echo "  FAIL  a second glyph path exists outside lib/mc/font"
    echo "RESULT mc-one-glyph-path: FAIL"
    exit 1
fi
echo "RESULT mc-one-glyph-path: ok"

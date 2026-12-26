#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0
# tools/docview/run_colorface.sh -- font.colr / cbdt / colorface against fontTools: the system's
# bitmap emoji font and a COLR font with more than 32 layers per glyph built from DejaVu.
# SKIP without fontTools or the fonts.
set -uo pipefail
cd "$(dirname "$0")/../.."
FIRNC="${FIRNC:-$(pwd)/compiler/target/release/firnc}"
export FIRNLIB="$(pwd)/lib"
EMOJI=/usr/share/fonts/truetype/noto/NotoColorEmoji.ttf
BASE=/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf
if ! python3 -c 'import fontTools' 2>/dev/null || [ ! -f "$EMOJI" ] || [ ! -f "$BASE" ]; then
    echo "  SKIP: fontTools, $EMOJI or $BASE missing"
    exit 0
fi
W=$(mktemp -d)
trap 'rm -rf "$W"' EXIT
"$FIRNC" -o "$W/colorface" tools/docview/colorfacemain.fi > "$W/build.log" 2>&1 || { echo "  FAIL colorfacemain build"; grep -A8 '^error' "$W/build.log" | head -12; exit 1; }
python3 tools/docview/colorface_cross.py --layers "$W/layers.ttf" "$BASE" > "$W/fixture.log" 2>&1 || { echo "  FAIL COLR fixture"; tail -3 "$W/fixture.log"; exit 1; }
rc=0
for font in "$EMOJI" "$W/layers.ttf"; do
    out=$(python3 tools/docview/colorface_cross.py "$W/colorface" "$font") || rc=1
    echo "  $(basename "$font"): $(tail -n 3 <<<"$out")"
done
exit $rc

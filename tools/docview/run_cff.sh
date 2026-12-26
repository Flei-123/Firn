#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0
# tools/docview/run_cff.sh -- font.cff / font.cff2 / font.cffcs against fontTools, glyph by glyph:
# the system's CFF fonts and a variable CFF2 font built from one of them (charstrings with `blend`).
# SKIP without fontTools or the fonts.
set -uo pipefail
cd "$(dirname "$0")/../.."
FIRNC="${FIRNC:-$(pwd)/compiler/target/release/firnc}"
export FIRNLIB="$(pwd)/lib"
FONTS=/usr/share/fonts/opentype/urw-base35
if ! python3 -c 'import fontTools' 2>/dev/null || [ ! -f "$FONTS/NimbusSans-Regular.otf" ]; then
    echo "  SKIP: fontTools or $FONTS missing"
    exit 0
fi
W=$(mktemp -d)
trap 'rm -rf "$W"' EXIT
"$FIRNC" -o "$W/cffmain" tools/docview/cffmain.fi > "$W/build.log" 2>&1 || { echo "  FAIL cffmain build"; grep -A8 '^error' "$W/build.log" | head -12; exit 1; }
python3 tools/docview/cff2_fixture.py "$FONTS/NimbusSans-Regular.otf" "$W/variable.otf" > "$W/fixture.log" 2>&1 || { echo "  FAIL cff2 fixture"; tail -3 "$W/fixture.log"; exit 1; }
rc=0
for font in "$FONTS/NimbusSans-Regular.otf" "$FONTS/P052-Italic.otf" "$FONTS/NimbusMonoPS-Regular.otf" "$W/variable.otf"; do
    out=$(python3 tools/docview/cff_cross.py "$W/cffmain" "$font") || rc=1
    echo "  $(basename "$font"): $(tail -n 1 <<<"$out")"
done
exit $rc

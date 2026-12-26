#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0
# tools/docview/run_layout.sh -- GSUB/GPOS of lib/font against HarfBuzz for every TrueType font of the system,
# and the same readers on damaged copies of them. SKIP without uharfbuzz or fonts.
set -uo pipefail
cd "$(dirname "$0")/../.."
FIRNC="${FIRNC:-$(pwd)/compiler/target/release/firnc}"
export FIRNLIB="$(pwd)/lib"
mapfile -t fonts < <(find /usr/share/fonts -name '*.ttf' 2>/dev/null | sort)
if ! python3 -c 'import uharfbuzz' 2>/dev/null || [ ${#fonts[@]} -eq 0 ]; then
    echo "  SKIP: uharfbuzz or /usr/share/fonts missing"
    exit 0
fi
W=$(mktemp -d)
trap 'rm -rf "$W"' EXIT
"$FIRNC" -o "$W/layout" tools/docview/layoutmain.fi > "$W/build.log" 2>&1 || { echo "  FAIL layoutmain build"; grep -A8 '^error' "$W/build.log" | head -12; exit 1; }
echo "  $(python3 tools/docview/layout_select_check.py "$W/layout" | tail -n 8)"
python3 tools/docview/layout_select_check.py "$W/layout" > /dev/null || exit 1
out=$(python3 tools/docview/layout_cross.py "$W/layout" "${fonts[@]}")
rc=$?
echo "  $(tail -n 8 <<<"$out")"
exit $rc

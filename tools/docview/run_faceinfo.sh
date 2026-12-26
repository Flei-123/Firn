#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0
# tools/docview/run_faceinfo.sh -- font.faceinfo and the cmap lookup against fontTools for every
# TrueType font of the system. SKIP without fontTools or fonts.
set -uo pipefail
cd "$(dirname "$0")/../.."
FIRNC="${FIRNC:-$(pwd)/compiler/target/release/firnc}"
export FIRNLIB="$(pwd)/lib"
mapfile -t fonts < <(find /usr/share/fonts -name '*.ttf' 2>/dev/null | sort)
if ! python3 -c 'import fontTools' 2>/dev/null || [ ${#fonts[@]} -eq 0 ]; then
    echo "  SKIP: fontTools or /usr/share/fonts missing"
    exit 0
fi
W=$(mktemp -d)
trap 'rm -rf "$W"' EXIT
"$FIRNC" -o "$W/faceinfo" tools/docview/faceinfomain.fi > "$W/build.log" 2>&1 || { echo "  FAIL faceinfomain build"; grep -A8 '^error' "$W/build.log" | head -12; exit 1; }
out=$(python3 tools/docview/faceinfo_cross.py "$W/faceinfo" "${fonts[@]}")
rc=$?
echo "  $(tail -n 8 <<<"$out")"
exit $rc

#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0
# tools/font/run.sh -- OpenType/CFF and variable fonts through font.ttf against fontTools. SKIP without fontTools.
set -uo pipefail
cd "$(dirname "$0")/../.."
# Table directory, metrics, cmap choice and kern pairs are read in font.sfnt only.
if grep -nE '^fn (tag_eq|pick_cmap|cmap_score|cmap4|cmap12)\b' lib/font/ttf.fi; then
    echo "  FAIL: lib/font/ttf.fi reads the sfnt layout itself; use font.sfnt"
    exit 1
fi
FIRNC="${FIRNC:-$(pwd)/compiler/target/release/firnc}"
export FIRNLIB="$(pwd)/lib"
W=$(mktemp -d)
trap 'rm -rf "$W"' EXIT
# A kernel draws its text with font.ttf: everything it imports has to build without a heap, syscalls or unmarked floats.
printf 'profile kernel\nimport font.ttf\n' > "$W/kernel.fi"
if ! "$FIRNC" --profile=kernel -c "$W/kernel.fi" -o "$W/kernel.o" > "$W/kernel.log" 2>&1; then
    echo "  FAIL font.ttf does not build for profile kernel"; head -20 "$W/kernel.log"; exit 1
fi
echo "  OK    font.ttf builds for profile kernel"
if ! python3 -c 'import fontTools' 2>/dev/null; then
    echo "  SKIP: fontTools missing"
    exit 0
fi
"$FIRNC" -o "$W/cffload" tools/font/cffload_main.fi > "$W/build.log" 2>&1 || { echo "  FAIL cffload_main build"; head -20 "$W/build.log"; exit 1; }
PYTHONDONTWRITEBYTECODE=1 python3 -I tools/font/cffload.py "$W/cffload" || exit 1
"$FIRNC" -o "$W/varfont" tools/font/varfont_main.fi > "$W/build.log" 2>&1 || { echo "  FAIL varfont_main build"; head -20 "$W/build.log"; exit 1; }
PYTHONDONTWRITEBYTECODE=1 python3 -I tools/font/varfont.py "$W/varfont"

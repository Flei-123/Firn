#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0
# tools/font/run.sh -- OpenType/CFF fonts through font.ttf against fontTools. SKIP without fontTools.
set -uo pipefail
cd "$(dirname "$0")/../.."
FIRNC="${FIRNC:-$(pwd)/compiler/target/release/firnc}"
export FIRNLIB="$(pwd)/lib"
if ! python3 -c 'import fontTools' 2>/dev/null; then
    echo "  SKIP: fontTools missing"
    exit 0
fi
W=$(mktemp -d)
trap 'rm -rf "$W"' EXIT
"$FIRNC" -o "$W/cffload" tools/font/cffload_main.fi > "$W/build.log" 2>&1 || { echo "  FAIL cffload_main build"; head -20 "$W/build.log"; exit 1; }
PYTHONDONTWRITEBYTECODE=1 python3 -I tools/font/cffload.py "$W/cffload"

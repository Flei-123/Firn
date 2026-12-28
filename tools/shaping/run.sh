#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0
# tools/shaping/run.sh -- fui.runshape against HarfBuzz. SKIP without uharfbuzz.
set -uo pipefail
cd "$(dirname "$0")/../.."
FIRNC="${FIRNC:-$(pwd)/compiler/target/release/firnc}"
export FIRNLIB="$(pwd)/lib"
if ! python3 -c 'import uharfbuzz' 2>/dev/null; then
    echo "  SKIP: uharfbuzz missing"
    exit 0
fi
W=$(mktemp -d)
trap 'rm -rf "$W"' EXIT
"$FIRNC" -o "$W/runshape" tools/shaping/runshape_main.fi > "$W/build.log" 2>&1 || { echo "  FAIL runshape_main build"; head -20 "$W/build.log"; exit 1; }
python3 -I tools/shaping/runshape_cross.py "$W/runshape"

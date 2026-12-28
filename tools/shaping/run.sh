#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0
# tools/shaping/run.sh -- fui.runshape against HarfBuzz. SKIP without uharfbuzz.
set -uo pipefail
cd "$(dirname "$0")/../.."
FIRNC="${FIRNC:-$(pwd)/compiler/target/release/firnc}"
export FIRNLIB="$(pwd)/lib"
bash tools/shaping/check_single_path.sh || exit 1
if ! python3 -c 'import uharfbuzz' 2>/dev/null; then
    echo "  SKIP: uharfbuzz missing"
    exit 0
fi
W=$(mktemp -d)
trap 'rm -rf "$W"' EXIT
"$FIRNC" -o "$W/runshape" tools/shaping/runshape_main.fi > "$W/build.log" 2>&1 || { echo "  FAIL runshape_main build"; head -20 "$W/build.log"; exit 1; }
# -B: no __pycache__ in the tree; the scripts import their neighbours, so no -I
export PYTHONDONTWRITEBYTECODE=1
python3 tools/shaping/runshape_cross.py "$W/runshape" || exit 1
python3 tools/shaping/damaged.py "$W/runshape"

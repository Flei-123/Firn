#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0
# tools/wasm/repaintarea.sh [tree] -- painted and presented area per frame in the browser (tools/fui/repaintarea_main.fi).
# [tree] = another source tree to measure (its lib/ and tools/fui/), default: this one.
set -euo pipefail
cd "$(dirname "$0")/../.."
ROOT=$(pwd)
TREE=${1:-$ROOT}
export FIRNC=${FIRNC:-$ROOT/compiler/target/release/firnc}
export FIRNLIB="$TREE/lib"
. tools/wasm/weblib.sh
D=$(mktemp -d)
trap 'rm -rf "$D"' EXIT
web_site_prepare "$D/site" ""
web_compile "$D/site/area.wasm" release-safe "$TREE/tools/fui/repaintarea_main.fi"
web_page_write "$D/site/area.html" area area.wasm
python3 tools/wasm/repaintarea.py "$D/site" area.html

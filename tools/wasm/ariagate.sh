#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0
# tools/wasm/ariagate.sh -- red when a screen reader in the browser cannot read or operate a canvas
# program (ariacheck.py over Chromium's accessibility tree).
#
#   bash tools/wasm/ariagate.sh        (FIRNC=<firnc>, KEEP=1 keeps $OUT)
set -uo pipefail
cd "$(dirname "$0")/../.."
ROOT=$(pwd)
export FIRNLIB="$ROOT/lib"
FIRNC=${FIRNC:-$ROOT/compiler/target/release/firnc}
. "$ROOT/tools/wasm/weblib.sh"
OUT=$(mktemp -d "${TMPDIR:-/tmp}/ariagate.XXXXXX")
[ -n "${KEEP:-}" ] && echo "ariagate: $OUT" || trap 'rm -rf "$OUT"' EXIT

web_site_prepare "$OUT/site" examples/fui_apps/data || exit 1
for page in aria_app:tools/wasm/probe/aria_app.fi settings:examples/fui_apps/settings/main.fi; do
    name=${page%%:*}
    web_compile "$OUT/site/$name.wasm" release-safe "${page#*:}" || { echo "ariagate: $name does not build"; exit 1; }
    web_page_write "$OUT/site/$name.html" "$name" "$name.wasm"
done

python3 -I tools/wasm/ariacheck.py "$OUT/site" "$OUT/shots" && echo "ARIAGATE PASSED" || { echo "ARIAGATE FAILED"; exit 1; }

#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0
# tools/wasm/sizegate.sh -- red when the web build of an app or the page's font downloads
# outgrow their budget (size_budget.tsv).
#
#   bash tools/wasm/sizegate.sh
#
# Over budget: find what got linked (wasm function sizes, data section) and cut it at the root;
# raise a budget only for a feature that was asked for.
set -uo pipefail
cd "$(dirname "$0")/../.."
ROOT=$(pwd)
export FIRNLIB="$ROOT/lib" FIRN_PRUNE_FIR=1
FIRNC=${FIRNC:-$ROOT/compiler/target/release/firnc}
. "$ROOT/tools/wasm/weblib.sh"
W=$(mktemp -d "${TMPDIR:-/tmp}/sizegate.XXXXXX")
trap 'rm -rf "$W"' EXIT
fail=0
apps=0

# The fonts every page downloads: same bytes in the repo's terms as a user's.
check_fonts() {
    local budget=$1 site=$W/site bytes kib fonts
    if ! web_site_prepare "$site" ""; then echo "FAILED fonts: build"; fail=1; return; fi
    mapfile -t fonts < <(web_font_sources)
    python3 -I "$WEB_TOOLS/webfonts_check.py" "$site" "${fonts[@]}" || fail=1
    bytes=$(cat "$site"/*.ttf.gz | wc -c)
    kib=$(((bytes + 1023) / 1024))
    if [ "$kib" -le "$budget" ]; then
        echo "OK     fonts: $kib KiB of $budget"
    else
        echo "FAILED fonts: $kib KiB, budget $budget"; fail=1
    fi
}

while IFS=$'\t' read -r app budget; do
    case $app in ''|'#'*) continue ;; esac
    if [ "$app" = @fonts ]; then check_fonts "$budget"; continue; fi
    apps=$((apps + 1))
    if ! web_compile "$W/$app.wasm" release-safe "examples/fui_apps/$app/main.fi" </dev/null; then
        echo "FAILED $app: build"; fail=1; continue
    fi
    bytes=$(stat -c %s "$W/$app.wasm")
    kib=$(((bytes + 1023) / 1024))
    if [ "$kib" -le "$budget" ]; then
        echo "OK     $app: $kib KiB of $budget"
    else
        echo "FAILED $app: $kib KiB, budget $budget"; fail=1
    fi
done < tools/wasm/size_budget.tsv
[ "$apps" -gt 0 ] || { echo "FAILED no app in tools/wasm/size_budget.tsv"; fail=1; }
exit "$fail"

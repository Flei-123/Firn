#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0
# tools/fui/docs_gate.sh -- GATE FOR THE fUi DOCUMENTATION (docs/fui*).
#
#   bash tools/fui/docs_gate.sh
#
# Links resolve, the generated pages are current and list every control, and every program in the documentation
# (catalogue calls, cookbook) compiles.
set -uo pipefail
cd "$(dirname "$0")/../.."
ROOT=$(pwd)
export FIRNLIB="$ROOT/lib"
FIRNC=${FIRNC:-$ROOT/compiler/target/release/firnc}
D=$(mktemp -d "${TMPDIR:-/tmp}/fuidocs.XXXXXX")
trap 'rm -rf "$D"' EXIT
fail=0

check() {
    local name=$1
    shift
    if "$@" >"$D/last.log" 2>&1; then
        echo "ok   $name"
    else
        echo "FAIL $name"
        head -20 "$D/last.log"
        fail=1
    fi
}

compile() {
    local source=$1 target
    for target in x86_64-linux wasm32-browser; do
        check "compile $(basename "$source") $target" "$FIRNC" --target="$target" --opt-level=dev -o "${source%.fi}.$target" "$source"
    done
}

check "links" python3 -I tools/doc/verify_hrefs.py docs/fui/*.md docs/fui-*.md docs/GAP-ANALYSE-0710.md
check "control catalogue covers the app API" python3 -I tools/doc/fui_catalog.py --check
check "API reference is current" bash tools/doc/fui_api.sh --check

check "catalogue calls written" python3 -I tools/doc/fui_catalog.py --snippet "$D/catalogue.fi"
check "compile catalogue calls" "$FIRNC" --opt-level=dev -o "$D/catalogue" "$D/catalogue.fi"
for source in $(python3 -I tools/doc/fui_snippets.py "$D" docs/fui/cookbook.md); do
    compile "$source"
done
exit $fail

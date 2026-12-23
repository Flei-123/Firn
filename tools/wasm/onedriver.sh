#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0
# tools/wasm/onedriver.sh -- ONE CHROMIUM DRIVER. Red when a second DevTools driver appears next to
# tools/wasm/cdp.py (a `class Browser`, or a script that starts Chromium with a debugging port).
#
#   bash tools/wasm/onedriver.sh      (exit 0 = only cdp.py; it also proves it can turn red)
set -uo pipefail
cd "$(dirname "$0")/../.."
PATTERN='^\s*class Browser\b|--remote-debugging-port'

# tools/playground keeps its own driver (Firn playground, not part of fUi)
copies() {
    grep -rnE "$PATTERN" --include='*.py' --include='*.mjs' --include='*.sh' "$@" \
        | grep -vE '(^|/)tools/(wasm/(cdp\.py|onedriver\.sh)|playground/)'
}

D=$(mktemp -d)
trap 'rm -rf "$D"' EXIT
printf 'class Browser:\n    pass\n' > "$D/second.py"
if ! copies "$D" > /dev/null; then
    echo "onedriver: FAILED, the check does not see a planted second driver"
    exit 1
fi
if copies tools; then
    echo "onedriver: FAILED, a second browser driver: use tools/wasm/cdp.py instead"
    exit 1
fi
echo "onedriver: tools/wasm/cdp.py is the only browser driver  OK"

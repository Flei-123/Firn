#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0
# tools/wasm/inputgate.sh -- THE fUi APPS IN THE BROWSER, OPERATED (tools/fui/run.sh section 18p5d).
#
#   screen apps: click, type, wheel, Tab focus, right click      (screeninput.py)
#   context menus: right click, long press, keyboard             (menucheck.py)
#   services demo: open, save, copy, paste, message, confirm     (servicecheck.py)
#   counter-probe: a loader that drops the right button must turn menucheck.py red
#
#   bash tools/wasm/inputgate.sh        (FIRNC=<firnc>, KEEP=1 keeps $OUT; exit 0 = all of it held)
set -uo pipefail
cd "$(dirname "$0")/../.."
ROOT=$(pwd)
export FIRNLIB="$ROOT/lib"
FIRNC=${FIRNC:-$ROOT/compiler/target/release/firnc}
. "$ROOT/tools/wasm/weblib.sh"
OUT=$(mktemp -d "${TMPDIR:-/tmp}/inputgate.XXXXXX")
[ -n "${KEEP:-}" ] || trap 'rm -rf "$OUT"' EXIT

PAGES="settings:examples/fui_apps/settings/main.fi notes:examples/fui_apps/notes/main.fi
dash:examples/fui_apps/dash/main.fi chat:examples/fui_apps/chat/main.fi form:examples/fui_apps/form/main.fi
gallery:examples/fui_apps/gallery/main.fi
svcdemo:examples/fui_apps/svcdemo/main.fi context:examples/fui/context.fi"

web_site_prepare "$OUT/site" examples/fui_apps/data
for page in $PAGES; do
    name=${page%%:*}
    web_compile "$OUT/site/$name.wasm" release-safe "${page#*:}" || { echo "inputgate: $name does not build"; exit 1; }
    web_page_write "$OUT/site/$name.html" "$name" "$name.wasm"
done

fail=0
for check in screeninput menucheck servicecheck; do
    echo "== $check =="
    python3 -I "tools/wasm/$check.py" "$OUT/site" "$OUT/shots" || fail=1
done

echo "== counter-probe: the right button dropped from the loader =="
cp -r "$OUT/site" "$OUT/probe"
sed -i 's/| (pressed(e, 2) ? 1024 : 0)//' "$OUT/probe/firn.js"
if cmp -s "$OUT/site/firn.js" "$OUT/probe/firn.js"; then
    echo "inputgate: the counter-probe changed nothing in firn.js"
    fail=1
else
    python3 -I tools/wasm/menucheck.py "$OUT/probe" "$OUT/probe-shots" > "$OUT/probe.log" 2>&1
    # the named line, not only the exit code: a browser that does not start is no proof
    if grep -q "right click on a row opens its menu.*FAILED" "$OUT/probe.log"; then
        echo "   red as it must be                                                        OK"
    else
        echo "inputgate: the counter-probe stayed green"
        tail -5 "$OUT/probe.log"
        fail=1
    fi
fi

[ "$fail" = 0 ] && echo "INPUTGATE PASSED" || echo "INPUTGATE FAILED"
exit $fail

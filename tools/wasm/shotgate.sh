#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0
# tools/wasm/shotgate.sh -- A WEB SCREENSHOT IS THE FINISHED PICTURE OR AN ERROR, NEVER AN EMPTY ONE.
#
#   bash tools/wasm/shotgate.sh        (FIRNC=<firnc>, REPEAT=<slow shots>, default 3; APP=<screen app>)
#
# The picture of a page that starts late must equal the one of a normal start; a page that paints
# nothing, and one that never says it is ready, must fail.
set -uo pipefail
cd "$(dirname "$0")/../.."
ROOT=$(pwd)
export FIRNLIB="$ROOT/lib"
FIRNC=${FIRNC:-$ROOT/compiler/target/release/firnc}
. "$ROOT/tools/testkit/testkit.sh"
. "$ROOT/tools/wasm/weblib.sh"
tk_tmpdir shotgate
APP=${APP:-gallery}
START_DELAY_MS=4000

web_site_prepare "$D/site" examples/fui_apps/data
web_compile "$D/site/$APP.wasm" release-safe "examples/fui_apps/$APP/main.fi" || exit 1
web_page_write "$D/site/$APP.html" "$APP" "$APP.wasm"

# site_with <name> <sed program on firn.js>: a copy of the site with a changed loader
site_with() {
    cp -r "$D/site" "$D/$1"
    sed -i "$2" "$D/$1/firn.js"
    if cmp -s "$D/site/firn.js" "$D/$1/firn.js"; then
        bad "the probe '$1' changed nothing in firn.js"
    fi
}

shot() { web_shot "$D/$1" "$APP.html" "$D/$1.png" 1100 700 "$D/$1.log"; }

same_picture() {
    python3 -I -c 'import sys; from PIL import Image, ImageChops
a, b = (Image.open(p).convert("RGB") for p in sys.argv[1:])
sys.exit(1 if ImageChops.difference(a, b).getbbox() else 0)' "$1" "$2"
}

site_with slow "s/^    const wasmAsked = fetch(wasm);/    await new Promise((r) => setTimeout(r, $START_DELAY_MS));\n&/"
site_with unpainted 's/ctx2d()\.putImageData(/void (/'
site_with silent "/dataset\.ready = 'yes'/d"

if shot site; then ok "normal start gives a picture"; else bad "normal start: $(cat "$D/site.log")"; fi
good=0
for ((i = 0; i < ${REPEAT:-3}; i++)); do
    if shot slow && same_picture "$D/site.png" "$D/slow.png"; then good=$((good + 1)); else bad "slow start, shot $i: $(cat "$D/slow.log")"; fi
done
[ "$good" = "${REPEAT:-3}" ] && ok "$good late starts, each the same picture as the normal one"
if ! shot unpainted && grep -q "blank" "$D/unpainted.log"; then ok "a page that paints nothing is an error"; else bad "unpainted page passed: $(cat "$D/unpainted.log")"; fi
if ! SHOT_TIMEOUT=10 shot silent && grep -q "never painted" "$D/silent.log"; then ok "a page without the ready signal is an error"; else bad "silent page passed: $(cat "$D/silent.log")"; fi

tk_summary shotgate

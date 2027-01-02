#!/bin/sh
# SPDX-License-Identifier: MPL-2.0
# tools/fui/repaintarea_live.sh -- the probe behind tools/{wasm,android}/repaintarea.sh (tools/fui/repaintarea_main.fi)
# gets through every case in a real X11 window. Then the same in a window painted on Vulkan (FUI_GPU=1), where no frame may
# paint more than its case allows: the only check that goes through the window host's GPU path. The CPU limits and the
# pixels: repaintarea_gate_main.fi.
set -eu
cd "$(dirname "$0")/../.."
. tools/fui/xvfb.sh
FIRNC=${FIRNC:-$PWD/compiler/target/release/firnc}
export FIRNLIB="$PWD/lib"
command -v Xvfb >/dev/null 2>&1 || { echo "REPAINTAREA LIVE: no Xvfb -- not testable"; exit 77; }
W=$(mktemp -d)
XPID=
trap '[ -z "$XPID" ] || kill "$XPID" 2>/dev/null; rm -rf "$W"' EXIT
fail() { echo "REPAINTAREA LIVE FAILED: $1"; exit 1; }
# run <binary> <log>
run() {
    timeout 120 "$1" >"$2" 2>&1 || { cat "$2"; fail "$1 exited with an error"; }
    cat "$2"
    grep 'AREA.*done' "$2" >/dev/null || fail "the probe did not finish"
}
"$FIRNC" --opt-level=dev -o "$W/probe" tools/fui/repaintarea_main.fi
"$FIRNC" --opt-level=dev -o "$W/probe_vk" tools/fui/repaintarea_vk_main.fi
start_xvfb "$W" 1024x768x24 || fail "Xvfb did not start"
run "$W/probe" "$W/probe.log"

echo "-- Vulkan window --"
FUI_GPU=1 run "$W/probe_vk" "$W/vk.log"
if ! grep -q '^gpu [23] ' "$W/vk.log"; then echo "REPAINTAREA LIVE: no Vulkan window -- GPU area not testable"; exit 77; fi
# 8 = what the 4 px damage tiles may add, in thousandths of the window (as in the headless gate)
awk '/AREA.*case=/ {
    for (i = 1; i <= NF; i++) { split($i, f, "="); v[f[1]] = f[2] }
    limit = v["bound_pm"] > 0 ? v["bound_pm"] + 8 : 0
    if (v["painted_pm"] + 0 > limit) { print "  too much painted: " v["case"] " " v["painted_pm"] " > " limit; bad = 1 }
    seen++
} END { exit bad || seen == 0 }' "$W/vk.log" || fail "the Vulkan window paints more than what changed"
echo "REPAINTAREA LIVE PASSED"

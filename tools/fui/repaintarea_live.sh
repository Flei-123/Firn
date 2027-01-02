#!/bin/sh
# SPDX-License-Identifier: MPL-2.0
# tools/fui/repaintarea_live.sh -- the probe behind tools/{wasm,android}/repaintarea.sh (tools/fui/repaintarea_main.fi)
# gets through every case in a real X11 window. The area limits themselves: repaintarea_gate_main.fi.
set -eu
cd "$(dirname "$0")/../.."
. tools/fui/xvfb.sh
FIRNC=${FIRNC:-$PWD/compiler/target/release/firnc}
export FIRNLIB="$PWD/lib"
command -v Xvfb >/dev/null 2>&1 || { echo "REPAINTAREA LIVE: no Xvfb -- not testable"; exit 77; }
W=$(mktemp -d)
XPID=
trap '[ -z "$XPID" ] || kill "$XPID" 2>/dev/null; rm -rf "$W"' EXIT
"$FIRNC" --opt-level=dev -o "$W/probe" tools/fui/repaintarea_main.fi
start_xvfb "$W" 1024x768x24 || { echo "REPAINTAREA LIVE: Xvfb did not start"; exit 1; }
timeout 120 "$W/probe" >"$W/probe.log" 2>&1 || { cat "$W/probe.log"; echo "REPAINTAREA LIVE FAILED"; exit 1; }
cat "$W/probe.log"
grep 'AREA.*done' "$W/probe.log" >/dev/null || { echo "REPAINTAREA LIVE FAILED: the probe did not finish"; exit 1; }
echo "REPAINTAREA LIVE PASSED"

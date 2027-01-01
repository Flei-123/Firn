#!/bin/sh
# SPDX-License-Identifier: MPL-2.0
# tools/fui/atspi.sh -- the AT-SPI bridge end to end on a PRIVATE dbus-daemon (no registry, no session bus).
#   FIRNC=... sh tools/fui/atspi.sh      builds tools/fui/atspi_main.fi, serves the tree, runs atspi_test.py
# Exit 0 = every check passed; 77 = the prerequisites are missing (dbus-daemon, python3 dbus).
set -u
cd "$(dirname "$0")/../.." || exit 2
FIRNC="${FIRNC:-firnc}"
command -v dbus-daemon >/dev/null 2>&1 || { echo "atspi: no dbus-daemon -- not testable"; exit 77; }
python3 -c 'import dbus' 2>/dev/null || { echo "atspi: python3 dbus missing -- not testable"; exit 77; }
D="$(mktemp -d)"
trap 'kill "$DPID" 2>/dev/null; kill "$APID" 2>/dev/null; kill "$XPID" 2>/dev/null; rm -rf "$D"' EXIT
DPID=""; APID=""; XPID=""
FIRNLIB="$PWD/lib" "$FIRNC" --opt-level=dev -o "$D/atspi" tools/fui/atspi_main.fi || { echo "atspi: build failed"; exit 1; }
. tools/fui/dbus.sh
start_private_bus "$D" || { echo "atspi: private bus did not start"; exit 1; }
FUI_ATSPI_ADDR="$BUS" FUI_ATSPI_JSON="$D/tree.json" "$D/atspi" >"$D/app.log" 2>&1 &
APID=$!
i=0
while ! grep -q "ATSPI READY" "$D/app.log" 2>/dev/null && [ $i -lt 600 ]; do sleep 0.1; i=$((i + 1)); done
grep -q "ATSPI READY" "$D/app.log" || { echo "atspi: the program did not come up"; cat "$D/app.log"; exit 1; }
head -n 1 "$D/app.log"
python3 -I tools/fui/atspi_test.py "$BUS" "$D/tree.json"
R=$?
wait "$APID" 2>/dev/null
tail -n 2 "$D/app.log"
[ $R -eq 0 ] || exit $R
# --- phase 2: the same tree in a REAL X11 window (own Xvfb), served from the window loop,
# on the same private bus (the first program has left it)
command -v Xvfb >/dev/null 2>&1 || { echo "atspi: no Xvfb -- the live window phase is not testable"; exit 0; }
FIRNLIB="$PWD/lib" "$FIRNC" --opt-level=dev -o "$D/atspilive" tools/fui/atspilive_main.fi || { echo "atspi: live build failed"; exit 1; }
. tools/fui/xvfb.sh
start_xvfb "$D" 1280x800x24 || { echo "atspi: Xvfb did not start -- live phase not testable"; exit 0; }
FUI_ATSPI="$BUS" "$D/atspilive" >"$D/live.log" 2>&1 &
APID=$!
i=0
while ! grep -q "ATSPI LIVE" "$D/live.log" 2>/dev/null && [ $i -lt 600 ]; do sleep 0.1; i=$((i + 1)); done
sleep 1
echo "-- live window ($(head -n 1 "$D/live.log"))"
python3 -I tools/fui/atspi_test.py "$BUS" "$D/tree.json" --live
R=$?
i=0
while kill -0 "$APID" 2>/dev/null && [ $i -lt 100 ]; do sleep 0.1; i=$((i + 1)); done
kill -0 "$APID" 2>/dev/null && { echo "  WRONG the window did not close after the Quit action"; R=1; }
[ $R -eq 0 ] || exit $R
# --- phase 3: what only a real window answers (character boxes, clipboard, tables, row events)
command -v xdotool >/dev/null 2>&1 || { echo "atspi: no xdotool -- the window event phase is not testable"; exit 0; }
FUI_ATSPI="$BUS" FUI_ATSPI_EXTRA=1 "$D/atspilive" >"$D/extra.log" 2>&1 &
APID=$!
i=0
while ! grep -q "ATSPI LIVE" "$D/extra.log" 2>/dev/null && [ $i -lt 600 ]; do sleep 0.1; i=$((i + 1)); done
echo "-- window events"
python3 -I tools/fui/atspi_live_test.py "$BUS"
exit $?

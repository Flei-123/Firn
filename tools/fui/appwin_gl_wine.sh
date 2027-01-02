#!/bin/bash
# SPDX-License-Identifier: MPL-2.0
# tools/fui/appwin_gl_wine.sh -- with two OpenGL windows (Wine) the first one still repaints (tools/fui/appwin_gl_main.fi).
# Exit 77 = no Wine / Xvfb / xdotool / Pillow, or no OpenGL window.
set -u
R=$(cd "$(dirname "$0")/../.." && pwd)
. "$R/tools/testkit/firnc.sh"
for tool in Xvfb xdotool /usr/lib/wine/wine64; do
  command -v "$tool" >/dev/null 2>&1 || { echo "appwin_gl_wine: $tool missing"; exit 77; }
done
python3 -I -c "from PIL import ImageGrab" 2>/dev/null || { echo "appwin_gl_wine: Pillow missing"; exit 77; }
D=$(mktemp -d)
export WINEPREFIX=$D/wp WINEDEBUG=-all WINEDLLOVERRIDES="mscoree,mshtml=d"
XPID=""
cleanup() {
  wineserver -k >/dev/null 2>&1
  sleep 1
  [ -z "$XPID" ] || kill "$XPID" 2>/dev/null
  rm -rf "$D"
}
trap cleanup EXIT
. "$R/tools/fui/wineboot.sh"
wine_boot || exit 2
FIRNLIB=$R/lib $FIRNC --opt-level=dev --target=x86_64-windows -o "$D/two.exe" "$R/tools/fui/appwin_gl_main.fi" || exit 2
. "$R/tools/fui/xvfb.sh"
start_xvfb "$D" 1280x800x24 || { echo "appwin_gl_wine: Xvfb did not start" >&2; exit 2; }
timeout 90 /usr/lib/wine/wine64 "$D/two.exe" >"$D/out.txt" 2>&1 &
for _ in $(seq 60); do
  second=$(xdotool search --name "Second window" 2>/dev/null | head -1)
  [ -n "$second" ] && break
  sleep 1
done
[ -n "$second" ] || { echo "APPWIN GL FAILED: no second window"; cat "$D/out.txt"; exit 1; }
grep -q '^gpu ' "$D/out.txt" || { echo "appwin_gl_wine: no OpenGL window"; exit 77; }
# out of the way: both windows start at the same place
xdotool windowmove "$second" 920 100
sleep 10
first=$(xdotool search --name "First window" | head -1)
eval "$(xdotool getwindowgeometry --shell "$first")"
# the long text is ink far left of the middle; the single letter it replaced is not
python3 -I - "$X" "$Y" <<'PY' || { echo "APPWIN GL FAILED: the first window did not repaint"; exit 1; }
import os, sys
from PIL import ImageGrab
x, y = int(sys.argv[1]), int(sys.argv[2])
row = ImageGrab.grab(xdisplay=os.environ["DISPLAY"]).convert("L").crop((x + 250, y + 200, x + 350, y + 300))
sys.exit(0 if row.getextrema()[0] < 128 else 1)
PY
echo "APPWIN GL PASSED"

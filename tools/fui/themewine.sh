#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0
# tools/fui/themewine.sh [shot-dir] -- the saved theme on Windows (under Wine + Xvfb): the store
# cases, then a real window: apply by keyboard, restart, undo, the default folder in %APPDATA%.
set -euo pipefail
cd "$(dirname "$0")/../.."
export FIRNLIB="$PWD/lib"
FIRNC=${FIRNC:-$PWD/compiler/target/release/firnc}
W=$(mktemp -d "${TMPDIR:-/tmp}/themewine.XXXXXX")
SHOTS=${1:-$W/shots}
mkdir -p "$SHOTS" "$W/store"
export WINEPREFIX="$W/prefix" WINEDEBUG=-all
[ -x /usr/lib/wine/wine64 ] && command -v Xvfb >/dev/null && command -v xdotool >/dev/null ||
    { echo "THEME WINDOWS: no Wine, Xvfb or xdotool -- not testable"; exit 77; }
trap 'wineserver -k >/dev/null 2>&1 || true; kill "${XPID:-}" 2>/dev/null || true; rm -rf "$W"' EXIT
. tools/fui/xvfb.sh
. tools/fui/wineboot.sh

"$FIRNC" --target=x86_64-windows -o "$W/themestore.exe" tools/fui/themestore_main.fi
# built from a copy: next to it in tools/fui, window/backend.fi would pick X11 over Win32
cp tools/fui/themeapply_main.fi "$W/"
"$FIRNC" --target=x86_64-windows -o "$W/themeapply.exe" "$W/themeapply_main.fi"
start_xvfb "$W" 800x600x24
wine_boot
FUI_THEME_DIR="Z:$W/store" WINEPATH= timeout 300 wine "$W/themestore.exe" | tr -d '\r' | tail -1 | tee "$W/store.txt"
grep -Eq '^THEME STORE: ([0-9]+)/\1 ' "$W/store.txt"

FAILED=0
check() {
    if [ "$2" = "$3" ]; then echo "$1 OK"; else echo "$1 FAIL ($2, want $3)"; FAILED=1; fi
}
# the colour of a pixel right of every widget, inside the window
ground() {
    xwd -silent -id "$WIN" | python3 -I tools/fui/xwd2png.py /dev/stdin "$SHOTS/$1.png" >/dev/null
    python3 -I -c 'import sys; from PIL import Image; i = Image.open(sys.argv[1]).convert("RGB"); print("%02x%02x%02x" % i.getpixel((i.width - 8, i.height - 8)))' "$SHOTS/$1.png"
}
launch() {
    wine "$W/themeapply.exe" >/dev/null 2>&1 &
    WIN=""
    for _ in $(seq 300); do
        WIN=$(xdotool search --name "^Theme follower$" 2>/dev/null | head -1) || true
        [ -z "$WIN" ] || break
        sleep 0.2
    done
    [ -n "$WIN" ] || { echo "THEME WINDOWS: no window"; exit 1; }
    sleep 3
    xdotool windowfocus "$WIN" >/dev/null 2>&1 || true
}
quit() { wineserver -k >/dev/null 2>&1 || true; sleep 2; }
# clicks, not Tab: a cold Wine under load drops or repeats injected keys (keyboard use has its own tests)
click() { xdotool mousemove --window "$WIN" 210 "$1" click 1; }
# polls until the window's ground is (or, with "not", is no longer) the given colour; prints the last one
settled() {
    local seen=""
    for _ in $(seq 40); do
        seen=$(ground "$1")
        if [ "$3" = not ]; then [ "$seen" = "$2" ] || break; else [ "$seen" != "$2" ] || break; fi
        sleep 0.5
    done
    echo "$seen"
}
NORD_Y=150
UNDO_Y=246

launch
PLAIN=$(ground win-1-plain)
click $NORD_Y
THEMED=$(settled win-2-nord "$PLAIN" not)
check "apply repaints the window:" "$([ "$THEMED" != "$PLAIN" ] && echo changed || echo same)" changed
quit
launch
check "a restart keeps the theme:" "$(ground win-3-nord-restart)" "$THEMED"
click $UNDO_Y
check "undo restores the look:" "$(settled win-4-undone "$PLAIN" is)" "$PLAIN"
STORE=$(find "$WINEPREFIX/drive_c/users" -type d -path '*AppData/Roaming/fui')
check "the default folder is %APPDATA%\\fui:" "$(cat "$STORE/previous")" nord
check "no half-written file is left:" "$(find "$STORE" -name '*.tmp-*' | wc -l)" 0
exit $FAILED

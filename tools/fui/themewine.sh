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
trap 'wineserver -k >/dev/null 2>&1 || true; kill "${XPID:-}" 2>/dev/null || true; rm -rf "$W"' EXIT
. tools/fui/xvfb.sh
. tools/fui/wineboot.sh

"$FIRNC" --target=x86_64-windows -o "$W/themestore.exe" tools/fui/themestore_main.fi
"$FIRNC" --target=x86_64-windows -o "$W/themeapply.exe" tools/fui/themeapply_main.fi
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
press() {
    for _ in $(seq "$1"); do xdotool key Tab; sleep 0.3; done
    xdotool key Return
    sleep 3
}

launch
PLAIN=$(ground win-1-plain)
press 1
THEMED=$(ground win-2-nord)
check "apply repaints the window:" "$([ "$THEMED" != "$PLAIN" ] && echo changed || echo same)" changed
quit
launch
check "a restart keeps the theme:" "$(ground win-3-nord-restart)" "$THEMED"
press 3
check "undo restores the look:" "$(ground win-4-undone)" "$PLAIN"
check "the default folder is %APPDATA%\\fui:" "$(find "$WINEPREFIX/drive_c/users" -path '*AppData/Roaming/fui/previous' -exec cat {} +)" nord
exit $FAILED

#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0
# tools/fui/winbackend_gate.sh -- the TARGET alone picks the window back end (lib/@<platform>/window/backend.fi),
# never the folder a program lies in (r639). Fails on a program-local window/backend.fi and on a program in
# tools/fui whose Windows build opens no window under Wine.
set -euo pipefail
cd "$(dirname "$0")/../.."
export FIRNLIB="$PWD/lib"
FIRNC=${FIRNC:-$PWD/compiler/target/release/firnc}

# A link beside a program is searched before the platform folder and would override the target.
STRAY=$(git ls-files '*window/backend.fi' | grep -v '^lib/' || true)
[ -z "$STRAY" ] || { echo "WINDOW BACKEND: program-local back end(s):"; echo "$STRAY"; exit 1; }

[ -x /usr/lib/wine/wine64 ] && command -v Xvfb >/dev/null && command -v xdotool >/dev/null ||
    { echo "WINDOW BACKEND: no Wine, Xvfb or xdotool -- not testable"; exit 77; }
W=$(mktemp -d "${TMPDIR:-/tmp}/winbackend.XXXXXX")
export WINEPREFIX="$W/prefix" WINEDEBUG=-all
trap 'wineserver -k >/dev/null 2>&1 || true; kill "${XPID:-}" 2>/dev/null || true; rm -rf "$W"' EXIT
. tools/fui/xvfb.sh
. tools/fui/wineboot.sh

# built straight out of tools/fui: that folder once carried an X11 back end of its own
"$FIRNC" --target=x86_64-windows -o "$W/app.exe" tools/fui/themeapply_main.fi
start_xvfb "$W" 800x600x24
wine_boot
FUI_THEME_DIR="Z:$W/store" wine "$W/app.exe" >"$W/app.log" 2>&1 &
for _ in $(seq 600); do
    if xdotool search --name "^Theme follower$" >/dev/null 2>&1; then
        echo "WINDOW BACKEND: a program in tools/fui opens its Windows window  OK"
        exit 0
    fi
    sleep 0.2
done
echo "WINDOW BACKEND: no window"
tail -5 "$W/app.log"
exit 1

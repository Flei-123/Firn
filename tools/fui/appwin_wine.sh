#!/bin/bash
set -u
R=$(cd "$(dirname "$0")/../.." && pwd)
FIRNC=${FIRNC:-/root/firn/compiler/target/release/firnc}
D=$(mktemp -d)
export WINEPREFIX=$D/wp WINEDEBUG=-all WINEDLLOVERRIDES="mscoree,mshtml=d"
XPID=""
cleanup() {
  /usr/lib/wine/wine64 wineboot -k >/dev/null 2>&1
  wineserver -k >/dev/null 2>&1
  sleep 1
  [ -z "$XPID" ] || kill "$XPID" 2>/dev/null
  rm -rf "$D"
}
trap cleanup EXIT
. "$R/tools/fui/wineboot.sh"
wine_boot || exit 2
command -v Xvfb >/dev/null 2>&1 || { echo "appwin_wine: Xvfb missing"; exit 77; }
cp "$R/tools/fui/appwin_live_main.fi" "$D/live_main.fi"
FIRNLIB=$R/lib $FIRNC --opt-level=dev --target=x86_64-windows -o "$D/live.exe" "$D/live_main.fi" || exit 2
. "$R/tools/fui/xvfb.sh"
start_xvfb "$D" 1280x800x24 || { echo "appwin_wine: Xvfb did not start" >&2; exit 2; }
timeout 60 /usr/lib/wine/wine64 "$D/live.exe" >"$D/out.txt" 2>&1
cat "$D/out.txt"
grep -q "child opened" "$D/out.txt" && grep -q "main quit" "$D/out.txt" && grep -q "child closed" "$D/out.txt"

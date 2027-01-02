#!/bin/sh
# SPDX-License-Identifier: MPL-2.0
# tools/dialog/filedlg_wine.sh -- the file dialog built for Windows, run under wine64: drive letters
# and paths beyond 260 characters. Exit 77 = wine or Xvfb missing.
set -e
cd "$(dirname "$0")/../.."
[ -x /usr/lib/wine/wine64 ] && command -v Xvfb >/dev/null 2>&1 || { echo "filedlg_wine: wine or Xvfb missing"; exit 77; }
export FIRNLIB="$(pwd)/lib"
FIRNC="${FIRNC:-$(pwd)/compiler/target/release/firnc}"
D=$(mktemp -d)
. tools/fui/wineboot.sh
. tools/fui/xvfb.sh
export WINEPREFIX=$D/wp WINEDEBUG=-all WINEDLLOVERRIDES="mscoree,mshtml=d"
trap '/usr/lib/wine/wine64 wineboot -k >/dev/null 2>&1; /usr/lib/wine/wineserver -w 2>/dev/null; [ -n "$XPID" ] && kill "$XPID" 2>/dev/null; rm -rf "$D"' EXIT
"$FIRNC" --opt-level=dev --target=x86_64-windows -o "$D/filedlg.exe" tools/dialog/filedlg_win_main.fi
start_xvfb "$D" 1280x800x24 || { echo "filedlg_wine: Xvfb did not start" >&2; exit 2; }
wine_boot
timeout 120 /usr/lib/wine/wine64 "$D/filedlg.exe"

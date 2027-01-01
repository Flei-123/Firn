#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0
# tools/fui/appshell_gate.sh -- fui.appshell (notification, tray, autostart) and lib/fui/docfile.fi: Linux in a
# real window (Xvfb, private D-Bus), Windows under Wine, and it still compiles for the web and Android.
set -uo pipefail
cd "$(dirname "$0")/../.."
FIRNC="${FIRNC:-$PWD/compiler/target/release/firnc}"
export FIRNLIB="$PWD/lib"
W=$(mktemp -d)
XPID=
trap '[ -n "$XPID" ] && kill "$XPID" 2>/dev/null; rm -rf "$W"' EXIT
. tools/fui/xvfb.sh
rc=0
fail() { echo "  FAIL  $*"; rc=1; }
build() {  # build <out> <src> [flags]
    local out="$1" src="$2"
    shift 2
    "$FIRNC" "$@" -o "$out" "$src" 2> "$W/build.log" || { fail "$src $* does not build"; grep -v RWX "$W/build.log" | head -8; return 1; }
}

build "$W/docfile" tools/fui/docfile_main.fi && { "$W/docfile" || rc=1; }
if command -v Xvfb >/dev/null && command -v dbus-daemon >/dev/null && python3 -c "import dbus, gi" 2>/dev/null; then
    start_xvfb "$W" 800x600x24 || fail "Xvfb did not start"
    build "$W/appshell" tools/fui/appshell_main.fi && { python3 -I tools/fui/appshell_check.py "$W/appshell" || rc=1; }
else
    echo "SKIP linux: needs Xvfb, dbus-daemon and python3-dbus"
fi
if build "$W/appshell.exe" tools/fui/appshell_main.fi --target=x86_64-windows && command -v wine >/dev/null && [ -n "$XPID" ]; then
    WINEPREFIX="$W/wine" WINEDEBUG=-all timeout 180 wine "$W/appshell.exe" --once 2>/dev/null | tr -d '\r' > "$W/wine.out"
    for want in "AUTOSTART-SET yes" "AUTOSTART-ON yes" "NOTIFY yes" "TRAY yes" "AUTOSTART-OFF yes" "AUTOSTART-STILL-ON no"; do
        if grep -qx "$want" "$W/wine.out"; then echo "  OK    wine: $want"; else fail "wine: $want"; fi
    done
    WINEPREFIX="$W/wine" wineserver -k 2>/dev/null
else
    echo "SKIP windows run: needs wine and Xvfb"
fi
build "$W/appshell.wasm" tools/fui/appshell_main.fi --target=wasm32-browser && echo "  OK    web build (stubs)"
build "$W/appshell.o" tools/fui/appshell_main.fi --target=x86_64-android --pic -c && echo "  OK    android build"
[ "$rc" = 0 ] && echo "APPSHELL PASSED" || echo "APPSHELL FAILED"
exit "$rc"

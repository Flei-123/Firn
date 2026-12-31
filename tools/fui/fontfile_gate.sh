#!/bin/sh
# Font loader gate: a font file that is cut short while loaded must not crash the program (plat.fontfile).
# usage: tools/fui/fontfile_gate.sh   Callers: tools/fui/run.sh. Exit 77 = no font to copy.
# The Wine half checks that Windows refuses the cut of a mapped file; it is skipped without Wine.
set -eu
cd "$(dirname "$0")/../.."
export FIRNLIB="$PWD/lib"
firnc=${FIRNC:-$PWD/compiler/target/release/firnc}
font=/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf
[ -f "$font" ] || { echo "font file gate: no DejaVu Sans"; exit 77; }
work=$(mktemp -d)
trap 'WINEPREFIX="$work/prefix" wineserver -k >/dev/null 2>&1 || true; rm -rf "$work"' EXIT
failed=0

expect() { # name, wanted exit code, wanted output, command...
    name=$1 want_rc=$2 want_out=$3 rc=0
    shift 3
    out=$("$@" 2>/dev/null) || rc=$?
    out=$(printf '%s' "$out" | tr -d '\r' | tr '\n' ' ')
    if [ "$rc" = "$want_rc" ] && [ "$out" = "$want_out" ]; then
        echo "  $name OK"
    else
        echo "  $name FAIL (exit $rc, '$out'; want $want_rc, '$want_out')"
        failed=1
    fi
}

"$firnc" tools/fui/fontcut_main.fi --opt-level=dev -o "$work/cut"
# a file outside the system directories must have been copied; mapped, this ends with SIGBUS
cp "$font" "$work/user.ttf"
expect "user font survives a cut" 0 "cut: done survived" "$work/cut" "$work/user.ttf"

if [ -x /usr/lib/wine/wine64 ]; then
    export WINEPREFIX="$work/prefix" WINEDEBUG=-all
    . tools/fui/wineboot.sh
    wine_boot
    "$firnc" tools/fui/fontcut_main.fi --target=x86_64-windows -o "$work/cut.exe"
    cp "$font" "$work/win.ttf"
    expect "windows refuses the cut" 0 "cut: refused survived" timeout 300 /usr/lib/wine/wine64 "$work/cut.exe" "Z:$work/win.ttf"
else
    echo "  windows: no Wine, skipped"
fi
[ "$failed" = 0 ] && echo "FONT FILE GATE PASSED" || { echo "FONT FILE GATE FAILED"; exit 1; }

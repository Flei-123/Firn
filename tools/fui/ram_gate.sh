#!/bin/sh
# RAM gate: the example apps must stay under their private-memory limit after start, natively and, where Wine is
# installed, as Windows programs.
# usage: tools/fui/ram_gate.sh [tree]   (tree = another checkout to judge, default this one)
# Callers: tools/fui/run.sh. Exit 77 = no Xvfb on this machine.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
tree=$(cd "${1:-$here/../..}" && pwd)
firnc=${FIRNC:-$tree/compiler/target/release/firnc}
command -v Xvfb > /dev/null || { echo "ram gate: no Xvfb"; exit 77; }
work=$(mktemp -d)
trap 'WINEPREFIX="$work/prefix" wineserver -k > /dev/null 2>&1 || true; rm -rf "$work"' EXIT

# build <output suffix> [compiler target option]
build() {
    for app in dash form files settings; do
        source=examples/fui_apps/$app/main.fi
        [ -f "$tree/examples/fui_apps/$app/firn.package" ] && source="--package examples/fui_apps/$app"
        # $source and $2 are meant to split into words
        (cd "$tree" && FIRNLIB="$tree/lib" "$firnc" $source ${2:-} --opt-level=release-fast -o "$work/$app$1")
    done
}

failed=0
build ""
python3 -I "$here/ram_gate.py" native "$work" "$tree/examples/fui_apps/data" || failed=1
if [ -x /usr/lib/wine/wine64 ]; then
    export WINEPREFIX="$work/prefix" WINEDEBUG=-all
    . "$here/wineboot.sh"
    wine_boot
    build .exe --target=x86_64-windows
    python3 -I "$here/ram_gate.py" windows "$work" "$tree/examples/fui_apps/data" || failed=1
else
    echo "ram gate: no Wine, Windows programs not measured"
fi
exit $failed

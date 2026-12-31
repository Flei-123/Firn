#!/bin/sh
# RAM gate: the example apps must stay under their private-memory limit after start.
# usage: tools/fui/ram_gate.sh [tree]   (tree = another checkout to judge, default this one)
# Callers: tools/fui/run.sh. Exit 77 = no Xvfb on this machine.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
tree=$(cd "${1:-$here/../..}" && pwd)
firnc=${FIRNC:-$tree/compiler/target/release/firnc}
command -v Xvfb > /dev/null || { echo "ram gate: no Xvfb"; exit 77; }
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
for app in dash form files settings; do
    if [ -f "$tree/examples/fui_apps/$app/firn.package" ]; then
        (cd "$tree" && FIRNLIB="$tree/lib" "$firnc" --package "examples/fui_apps/$app" --opt-level=release-fast -o "$work/$app")
    else
        (cd "$tree" && FIRNLIB="$tree/lib" "$firnc" "examples/fui_apps/$app/main.fi" --opt-level=release-fast -o "$work/$app")
    fi
done
python3 -I "$here/ram_gate.py" "$work" "$tree/examples/fui_apps/data"

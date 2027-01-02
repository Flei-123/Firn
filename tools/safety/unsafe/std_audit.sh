#!/usr/bin/env bash
# Every library file that std pulls in must be clean with unsafe sites as errors. Default mode stays quiet about library files, but a
# toolchain copy outside the library folder (a compiler inside a disk image) checks them as the program's own.
set -u
ROOT=$(cd "$(dirname "$0")/../../.." && pwd)
FIRNC=${FIRNC:-$ROOT/compiler/target/release/firnc}
export FIRNLIB=$ROOT/lib
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT
audit() {
    local module=$1 src="$WORK/$1.fi"
    printf 'import std.%s\nfn main(start: u64) -> i32 {\n    return 0\n}\n' "$module" >"$src"
    "$FIRNC" --unsafe=error --unsafe-scope=lib/ -c -o "$WORK/$module.o" "$src" 2>&1 |
        grep -A1 'is only allowed' | grep -- '-->'
}
export -f audit
export FIRNC WORK
(cd "$ROOT/lib/std" && find . -name '*.fi' | sed 's|^\./||; s|\.fi$||; s|/|.|g') |
    xargs -P 4 -I{} bash -c 'audit {}' | sort -u >"$WORK/sites"
cat "$WORK/sites"
[ ! -s "$WORK/sites" ]

#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0
# tools/windows/coff.sh [test.fi...] -- `firnc -c --target=x86_64-windows` writes COFF without `as`:
# each program is built directly (pe_image.rs) and as object + MinGW `ld`, both run under Wine and
# must agree. Needs x86_64-w64-mingw32-ld/-objdump and wine; skips without them.
set -uo pipefail
cd "$(dirname "$0")/../.."
ROOT=$(pwd)
. tools/testkit/firnc.sh
export FIRNLIB="$ROOT/lib" WINEDEBUG=-all
for tool in x86_64-w64-mingw32-ld x86_64-w64-mingw32-objdump wine; do
    command -v "$tool" > /dev/null || { echo "SKIP coff: $tool missing"; exit 0; }
done
W=$(mktemp -d)
trap 'rm -rf "$W"' EXIT
CASES=("$@")
[ ${#CASES[@]} -gt 0 ] || mapfile -t CASES < <(ls tests/*.fi | awk 'NR % 40 == 1')
TARGET=(--target=x86_64-windows --no-cache)
fail=0 compared=0
bad() { echo "FAIL coff: $*"; fail=$((fail + 1)); }

run() { # <exe> <out>: output and exit code of one program
    (cd "$W" && timeout 60 wine "$1" < /dev/null > "$2" 2>&1; echo "exit $?" >> "$2")
}

for src in "${CASES[@]}"; do
    rm -f "$W/direct.exe" "$W/linked.exe" "$W/unit.o"
    # Programs that do not build for Windows at all are the business of run.sh.
    "$FIRNC" "${TARGET[@]}" -o "$W/direct.exe" "$src" > /dev/null 2>&1 || continue
    # PATH without `as`: the object must come from the compiler alone.
    env PATH=/nonexistent "$FIRNC" "${TARGET[@]}" -c -o "$W/unit.o" "$src" > "$W/log" 2>&1 \
        || { bad "$src: -c: $(head -3 "$W/log")"; continue; }
    x86_64-w64-mingw32-objdump -t -r "$W/unit.o" > /dev/null 2> "$W/log" && [ ! -s "$W/log" ] \
        || { bad "$src: objdump: $(head -3 "$W/log")"; continue; }
    x86_64-w64-mingw32-ld -e _start --subsystem console -o "$W/linked.exe" "$W/unit.o" > "$W/log" 2>&1 \
        || { bad "$src: ld: $(head -3 "$W/log")"; continue; }
    run "$W/direct.exe" "$W/direct.out"
    run "$W/linked.exe" "$W/linked.out"
    cmp -s "$W/direct.out" "$W/linked.out" || bad "$src: direct and linked program disagree"
    compared=$((compared + 1))
done
echo "coff: $compared compared, $fail failed"
[ "$compared" -gt 0 ] && [ "$fail" -eq 0 ]

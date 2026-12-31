#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0
# tools/windows/debugheap.sh -- the debug heap on the Windows target, under Wine: rt.heap_free turns the block into
# reserved, inaccessible memory (MAP_FIXED|PROT_NONE in lib/rt). The use-after-free cases of tests/ must crash and
# the probe must find no block still committed.
set -uo pipefail
cd "$(dirname "$0")/../.."
. tools/testkit/firnc.sh
export FIRNLIB="$PWD/lib" WINEDEBUG=-all WINEARCH=win64
WINE=${WINE:-$(command -v wine64 || command -v wine || true)}
[ -n "$WINE" ] || { echo "RESULT win-debugheap: SKIP (no wine)"; exit 0; }
WORK=$(mktemp -d)
export WINEPREFIX="$WORK/wp"
trap 'wineserver -k 2>/dev/null; rm -rf "$WORK"' EXIT
# how Wine reports an access violation that nobody handles: the low byte of 0xC0000005
ACCESS_VIOLATION=5
rc=0

run_exe() {
    "$FIRNC" --target=x86_64-windows -o "$WORK/t.exe" "$1" >"$WORK/build.log" 2>&1 \
        || { head -5 "$WORK/build.log"; echo "FAIL build $1"; exit 1; }
    timeout 120 "$WINE" "$WORK/t.exe" </dev/null 2>/dev/null
}
verdict() {
    if [ "$2" = "$3" ]; then echo "  OK    $1: $2"; else echo "  FAIL  $1: $2 (want $3)"; rc=1; fi
}

for t in tests/486[456]_safety_debug_heap_*.fi; do
    run_exe "$t" >/dev/null
    code=$?
    verdict "$(basename "$t" .fi)" "exit $code" "exit $ACCESS_VIOLATION"
done
verdict "freed blocks" "$(run_exe tools/windows/debugheap.fi | tr -d '\r')" "HELD 0 REUSED 0"

[ $rc -eq 0 ] && echo "RESULT win-debugheap: ok" || echo "RESULT win-debugheap: FAIL"
exit $rc

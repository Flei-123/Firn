#!/usr/bin/env bash
# Builds every measuring program in place; run.sh only runs by hand, so without
# this check a compiler rule change breaks them unnoticed (r1818).
set -uo pipefail
cd "$(dirname "$0")/../.."
FIRNC=${FIRNC:-$PWD/compiler/target/release/firnc}
export FIRNLIB=$PWD/lib
D=$(mktemp -d)
trap 'rm -rf "$D"' EXIT
fail=0
total=0
for src in tools/gc_meas/*.fi; do
    total=$((total + 1))
    if ! "$FIRNC" --no-cache "$src" -o "$D/out" >"$D/log" 2>&1; then
        echo "FAIL $src"
        head -5 "$D/log"
        fail=$((fail + 1))
    fi
done
echo "gc_meas: $((total - fail)) built, $fail failed"
[ "$fail" -eq 0 ]

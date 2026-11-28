#!/usr/bin/env bash
set -euo pipefail
asm="${1:?asm file}"
prefix="${2:?output prefix}"
symbol="${3:-_F0.quicksort}"
for shift in 0 16 32 48; do
    dir=$(mktemp -d)
    trap 'rm -rf "$dir"' EXIT
    awk -v k="$shift" -v sym="$symbol" '$0 == ".globl " sym && !done { print ".p2align 6"; print ".skip " k ", 0x90"; done = 1 } { print }' "$asm" > "$dir/x.s"
    as --64 -o "$dir/x.o" "$dir/x.s"
    ld -n -o "${prefix}_a${shift}" "$dir/x.o" 2>/dev/null
    rm -rf "$dir"
done

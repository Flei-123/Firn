#!/usr/bin/env bash
# x86-64 baseline of lib/ is SSE2. A file that uses a newer instruction has to ask std.cpu first;
# the programs below then have to run on an emulated processor that has nothing newer.
set -uo pipefail
cd "$(dirname "$0")/../.."
ROOT=$PWD
FIRNC=${FIRNC:-$ROOT/compiler/target/release/firnc}
PROGRAMS="tests/6792_simd_lanes.fi tests/8470_std_simd_sse2_helpers.fi tests/7812_checksums.fi tests/7872_nv12_to_rgba.fi tests/8460_str_search_page_end.fi tests/8461_jpeg_simd_page_end.fi"
NEWER='__v128_(mullo32|mini32|maxi32|packus32|set_u32|shuffle8|alignr|blend16|maddubs)\(|__(aesenc|aesdec|sha256|pclmulqdq|crc32_)'
# Vector kernels whose only caller asks: "<kernel>:<caller>".
ASKED_BY_CALLER="lib/compress/crc32_clmul.fi:lib/compress/crc32_slice.fi"
D=$(mktemp -d)
trap 'rm -rf "$D"' EXIT
failed=0

# lib/firnc1 is the compiler (it names the intrinsics, it does not run them), lib/mc is covered by its own callers.
while read -r file; do
    for pair in $ASKED_BY_CALLER; do
        [ "${pair%%:*}" = "$file" ] && file=${pair##*:}
    done
    if ! grep -E '(has_cached|cpu\.has_)' "$file" >/dev/null; then
        echo "FAIL: $file uses an instruction above SSE2 without asking std.cpu"
        failed=1
    fi
done < <(grep -rlE "$NEWER" lib --include='*.fi' | grep -vE '^lib/(firnc1|mc)/')

if command -v qemu-x86_64 >/dev/null; then
    for program in $PROGRAMS; do
        if ! FIRNLIB=$ROOT/lib "$FIRNC" "$program" -o "$D/program" >"$D/log" 2>&1; then
            echo "FAIL: $program does not build"; head -20 "$D/log"; failed=1
        elif ! qemu-x86_64 -cpu qemu64 "$D/program" >"$D/log" 2>&1; then
            echo "FAIL: $program on an SSE2 processor"; tail -5 "$D/log"; failed=1
        fi
    done
else
    echo "SKIP: qemu-x86_64 not found, programs not run"
fi

[ "$failed" = 0 ] && echo "OK: lib/ runs on the SSE2 baseline"
exit "$failed"

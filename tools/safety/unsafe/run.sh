#!/usr/bin/env bash
set -u
ROOT=$(cd "$(dirname "$0")/../../.." && pwd)
FIRNC=${FIRNC:-$ROOT/compiler/target/release/firnc}
export FIRNLIB=${FIRNLIB:-$ROOT/lib}
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT
fail=0
check() {
    local name=$1 want=$2 got=$3
    if [ "$want" = "$got" ]; then
        echo "ok   $name"
    else
        echo "FAIL $name: want '$want' got '$got'"
        fail=$((fail + 1))
    fi
}
build() {
    "$FIRNC" "$@" -o "$WORK/out" >"$WORK/log" 2>&1
    echo $?
}
D=$ROOT/tools/safety/unsafe
# Both compilers have to agree, so the second one is built when nobody passes it.
if [ -z "${FIRNC1:-}" ]; then
    FIRNC1=$WORK/firnc1
    "$FIRNC" "$ROOT/bin/firnc1.fi" -o "$FIRNC1" || exit 1
fi
check "outside, mode default fails" 1 "$(build "$D/outside.fi")"
check "outside, default rejects own files" 2 "$(grep -c '^error\[F[0-9]*\]: .* is only allowed' "$WORK/log")"
check "outside, default rejects again when rebuilt" 1 "$(build "$D/outside.fi")"
check "library site, default stays quiet" 0 "$(FIRNLIB="$D/fixture_lib" build "$D/uses_library.fi" >/dev/null; grep -c 'warning\[' "$WORK/log")"
check "library site, explicit warn reports" 2 "$(FIRNLIB="$D/fixture_lib" build --unsafe=warn "$D/uses_library.fi" >/dev/null; grep -c 'warning\[' "$WORK/log")"
for compiler in "$FIRNC" "$FIRNC1"; do
    "$compiler" "$D/generated.fi" -o "$WORK/out" >"$WORK/log" 2>&1
    check "generated code quiet ($(basename "$compiler"))" 0 "$(grep -c 'warning\[' "$WORK/log")"
    check "generated code runs ($(basename "$compiler"))" 4 "$("$WORK/out" >/dev/null 2>&1; echo $?)"
done
# lent.fi writes no raw pointer, raw.fi writes eight operations on one. The
# libraries they load are out of scope, the async frame code is not.
OWN_FILES=(--unsafe=error --unsafe-scope=safety/unsafe/ "--unsafe-scope=<async")
rawfiles=()
for compiler in "$FIRNC" "$FIRNC1"; do
    name=$(basename "$compiler")
    "$compiler" "$D/lent.fi" -o "$WORK/out" >"$WORK/log" 2>&1
    check "lent pointers, default quiet ($name)" 0 "$(grep -c 'only allowed' "$WORK/log")"
    check "lent pointers, runs ($name)" 0 "$("$WORK/out" >/dev/null 2>&1; echo $?)"
    "$compiler" "${OWN_FILES[@]}" "$D/lent.fi" -o "$WORK/out" >"$WORK/log" 2>&1
    check "lent pointers, mode error ($name)" 0 "$?"
    "$compiler" "${OWN_FILES[@]}" "$D/raw.fi" -o "$WORK/out" >"$WORK/log" 2>&1
    check "raw pointer operations, mode error ($name)" 8 "$(grep -c '^error\[F[0-9]*\]: .* is only allowed' "$WORK/log")"
    grep -A1 '^error\[F[0-9]*\]: .* is only allowed' "$WORK/log" | grep -v '^--$' >"$WORK/raw.$name"
    rawfiles+=("$WORK/raw.$name")
done
lendfiles=()
for compiler in "$FIRNC" "$FIRNC1"; do
    name=$(basename "$compiler")
    "$compiler" "${OWN_FILES[@]}" "$D/lend.fi" -o "$WORK/out" >"$WORK/log" 2>&1
    check "raw pointer lent, mode error ($name)" 5 "$(grep -c '^error\[F[0-9]*\]: lending a raw pointer' "$WORK/log")"
    grep -A1 '^error\[F[0-9]*\]: lending' "$WORK/log" | grep -v '^--$' >"$WORK/lend.$name"
    lendfiles+=("$WORK/lend.$name")
    "$compiler" "${OWN_FILES[@]}" "$D/lend_wrapped.fi" -o "$WORK/out" >"$WORK/log" 2>&1
    check "vouched and safe lends ($name)" 0 "$?"
    check "vouched and safe lends run ($name)" 51 "$("$WORK/out" >/dev/null 2>&1; echo $?)"
done
check "twin lend texts and positions" "$(md5sum <"${lendfiles[0]}")" "$(md5sum <"${lendfiles[1]}")"
check "twin raw pointer texts and positions" "$(md5sum <"${rawfiles[0]}")" "$(md5sum <"${rawfiles[1]}")"
check "outside, mode off" 0 "$(build --unsafe=off "$D/outside.fi")"
check "outside, mode off is quiet" 0 "$(grep -c 'warning\[' "$WORK/log")"
check "outside, mode warn builds" 0 "$(build --unsafe=warn "$D/outside.fi")"
check "outside, mode warn reports cast" 1 "$(grep -c 'warning\[F[0-9]*\]: a raw pointer cast' "$WORK/log")"
check "outside, mode warn reports deref" 1 "$(grep -c 'warning\[F[0-9]*\]: dereferencing a raw pointer' "$WORK/log")"
check "outside, mode error fails" 1 "$(build --unsafe=error "$D/outside.fi")"
check "outside, mode error reports 2" 2 "$(grep -c '^error\[F[0-9]*\]: .* is only allowed' "$WORK/log")"
check "outside, scope elsewhere" 0 "$(build --unsafe=error --unsafe-scope=/nowhere/ "$D/outside.fi")"
check "outside, scope here" 1 "$(build --unsafe=error --unsafe-scope=safety/unsafe/ "$D/outside.fi")"
check "wrapped, mode error" 0 "$(build --unsafe=error "$D/wrapped.fi")"
check "wrapped, runs" 10 "$("$WORK/out" >/dev/null 2>&1; echo $?)"
check "bad mode rejected" 2 "$(build --unsafe=maybe "$D/wrapped.fi")"
check "calls, mode warn reports 2" 2 "$(build --unsafe=warn "$D/calls.fi" >/dev/null; grep -c 'warning\[F[0-9]*\]: a call of an unsafe fn' "$WORK/log")"
check "calls, mode error fails" 1 "$(build --unsafe=error "$D/calls.fi")"
check "calls, mode off builds" 0 "$(build --unsafe=off "$D/calls.fi")"
check "wrapped call, mode error" 0 "$(build --unsafe=error "$D/wrapped_call.fi")"
check "wrapped call, runs" 3 "$("$WORK/out" >/dev/null 2>&1; echo $?)"
check "asm, mode warn reports" 1 "$(build --unsafe=warn "$D/asm.fi" >/dev/null; grep -c 'warning\[F[0-9]*\]: inline assembly is only allowed' "$WORK/log")"
check "asm, mode error fails" 1 "$(build --unsafe=error "$D/asm.fi")"
check "asm, mode off builds" 0 "$(build --unsafe=off "$D/asm.fi")"
check "asm wrapped, mode error" 0 "$(build --unsafe=error "$D/asm_wrapped.fi")"
check "asm wrapped, runs" 7 "$("$WORK/out" >/dev/null 2>&1; echo $?)"
for f in outside calls sites wrapped_call asm; do
    "$FIRNC" --unsafe=warn "$D/$f.fi" -o "$WORK/o0" 2>&1 | grep 'warning\[' >"$WORK/w0"
    "$FIRNC1" --unsafe=warn "$D/$f.fi" -o "$WORK/o1" 2>&1 | grep 'warning\[' >"$WORK/w1"
    check "twin warn $f" "$(md5sum <"$WORK/w0")" "$(md5sum <"$WORK/w1")"
    "$FIRNC" --unsafe=error "$D/$f.fi" -o "$WORK/o0" 2>&1 | grep -A1 '^error\[' | grep -v '^--$' >"$WORK/e0"
    "$FIRNC1" --unsafe=error "$D/$f.fi" -o "$WORK/o1" 2>&1 | grep -A1 '^error\[' | grep -v '^--$' | grep -v 'type checker reported' >"$WORK/e1"
    check "twin error $f" "$(md5sum <"$WORK/e0")" "$(md5sum <"$WORK/e1")"
done
for f in outside uses_library; do
    FIRNLIB="$D/fixture_lib" "$FIRNC" "$D/$f.fi" -o "$WORK/o0" 2>&1 | grep 'warning\[' >"$WORK/w0"
    FIRNLIB="$D/fixture_lib" "$FIRNC1" "$D/$f.fi" -o "$WORK/o1" 2>&1 | grep 'warning\[' >"$WORK/w1"
    check "twin default $f" "$(md5sum <"$WORK/w0")" "$(md5sum <"$WORK/w1")"
done
# A library file reached through a link from the program's folder is still a library.
mkdir "$WORK/linked"
ln -s "$D/fixture_lib/rawlib.fi" "$WORK/linked/rawlib.fi"
cp "$D/uses_library.fi" "$WORK/linked/"
for compiler in "$FIRNC" "$FIRNC1"; do
    FIRNLIB="$D/fixture_lib" "$compiler" "$WORK/linked/uses_library.fi" -o "$WORK/out" >"$WORK/log" 2>&1
    check "linked library not checked ($(basename "$compiler"))" 0 "$?"
done
# The GC runtime is embedded in the compiler, so the lib/ audit cannot see all
# of it: every runtime variant must build with its own sites as errors.
for variant in "" --gc-runtime=certus --gc-cards --ownership=strict; do
    check "gc runtime marked ${variant:-default}" 0 \
        "$(FIRNLIB="$ROOT/lib" build $variant --unsafe=error --unsafe-scope=lib/gc/ "$ROOT/tests/842_gcmap_basic.fi")"
done
check "std modules have no unmarked site" 0 "$(FIRNC="$FIRNC" bash "$D/std_audit.sh" >"$WORK/log"; echo $?)"
[ -s "$WORK/log" ] && head -20 "$WORK/log"
[ "$fail" -eq 0 ] || { echo "$fail failed"; exit 1; }
echo "all ok"

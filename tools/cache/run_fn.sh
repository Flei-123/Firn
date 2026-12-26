#!/usr/bin/env bash
# Proof for the function cache of firnc0 (roadmap r1115, docs/CACHE.md,
# "Function cache"): every build that may use it is byte identical to
# --no-cache, damaged and foreign entries are misses, parallel builds are safe.
# Usage: bash tools/cache/run_fn.sh
set -uo pipefail
cd "$(dirname "$0")/../.."
ROOT=$(pwd)
FIRNC=${FIRNC:-$ROOT/compiler/target/release/firnc}
T=$(mktemp -d)
trap 'rm -rf "$T"' EXIT
if [ ! -x "$FIRNC" ]; then
    cargo build --release --manifest-path compiler/Cargo.toml || exit 1
fi
FAIL=0
PASS=0
check() { if [ "$2" = "0" ]; then PASS=$((PASS + 1)); else echo "  FAIL  $1"; FAIL=$((FAIL + 1)); fi; }
# The test programs are small: without this the serial code generator (no memo) would run.
export FIRN_CACHE_LOG=1 FIRN_CACHE_DIR="$T/cache" FIRNLIB="$ROOT/lib" FIRN_CODEGEN_MIN_FUNCS=1
unset FIRN_NO_CACHE FIRN_FNCACHE FIRN_FNCACHE_VERIFY
SAFE=--opt-level=release-safe
cp tests/7680_fncache_effects.fi "$T/p.fi"
cp tools/cache/cases/main.fi tools/cache/cases/util.fi "$T/"
cd "$T"

# The one-line change of the marked statement.
edit() { sed -i "s|let seed: i64 = [0-9]* // EDIT|let seed: i64 = $1 // EDIT|" p.fi; }
# Without the whole build entries every build has to go through the passes.
drop_whole() { rm -f cache/objects/*.fc cache/objects/*.rm cache/objects/*.o; }
count() { sed -n "s/^cache: fn $2 hit=\([0-9]*\) miss=\([0-9]*\)$/\\$3/p" "$1"; }
pack() { ls cache/objects/*.fnp 2>/dev/null | head -1; }

# build <name> <args...>: cached build, then the same without any cache; 0 = identical.
same() {
    local name=$1
    shift
    "$FIRNC" "$@" -o "$name" 2> "$name.log" || return 1
    FIRN_CACHE_LOG= "$FIRNC" --no-cache "$@" -o "$name.plain" 2> /dev/null || return 1
    cmp -s "$name" "$name.plain"
}

echo "== 1. cold, one-line change =="
same cold $SAFE p.fi; check "cold build identical" $?
[ "$(count cold.log opt 1)" = "0" ] && [ "$(count cold.log opt 2)" -gt 0 ]; check "cold = only misses" $?
edit 2
same changed $SAFE p.fi; check "changed build identical" $?
[ "$(count changed.log opt 1)" -gt 0 ] && [ "$(count changed.log cg 1)" -gt 0 ]; check "both layers hit" $?
[ "$(count changed.log opt 2)" -lt "$(count changed.log opt 1)" ]; check "few functions re-optimized" $?
./changed; check "changed program runs" $?

echo "== 2. verify mode finds no difference =="
edit 3
FIRN_FNCACHE_VERIFY=1 same verified $SAFE p.fi; check "verify after a change" $?
drop_whole
FIRN_FNCACHE_VERIFY=1 same verified2 $SAFE p.fi; check "verify, everything hits" $?
[ "$(count verified2.log opt 2)" = "0" ]; check "nothing missed" $?

echo "== 2b. assembled functions =="
[ "$(count changed.log asm 1)" -gt 0 ]; check "assembler layer hits after a change" $?
[ "$(count verified2.log asm 2)" = "0" ]; check "assembler layer misses nothing" $?
FIRN_ASM_THREADS=1 FIRN_FNCACHE=0 FIRN_CACHE_LOG= "$FIRNC" --no-cache $SAFE p.fi -o serial 2> /dev/null
cmp -s serial verified2; check "identical to the serial assembler" $?

echo "== 3. other outputs and targets =="
for args in "--emit=asm $SAFE p.fi" "--emit=asm --target=aarch64-linux $SAFE p.fi" \
    "--emit=asm --opt-level=release-fast p.fi" "--emit=asm --opt-level=dev-fast p.fi" "--emit=asm --opt-level=dev p.fi" \
    "-c $SAFE main.fi"; do
    id=$(echo "$args" | tr -c 'a-z0-9' _)
    same "$id" $args; check "prime: $args" $?
    drop_whole
    FIRN_FNCACHE_VERIFY=1 same "$id" $args; check "replay: $args" $?
done

echo "== 4. switches =="
edit 4
FIRN_FNCACHE=0 same off $SAFE p.fi; check "FIRN_FNCACHE=0 identical" $?
[ -z "$(count off.log opt 1)" ]; check "FIRN_FNCACHE=0 has no counters" $?
drop_whole
FIRN_CODEGEN_THREADS=1 FIRN_OPT_THREADS=1 same serial $SAFE p.fi; check "single threaded identical" $?

echo "== 5. damaged and foreign entries =="
edit 5
# One pack only, so that pack() names the right one.
rm -f cache/objects/*
same damage $SAFE p.fi; check "prime" $?
for offset in 9 200 4000 60000; do
    drop_whole
    printf '\xff\x00\xff' | dd of="$(pack)" bs=1 seek=$offset conv=notrunc 2> /dev/null
    same damaged $SAFE p.fi; check "damaged at $offset identical" $?
done
drop_whole
truncate -s 1000 "$(pack)"
same truncated $SAFE p.fi; check "truncated pack identical" $?
[ "$(count truncated.log opt 2)" -gt 0 ]; check "truncated pack misses" $?
mine=$(pack)
rm -f cache/objects/*
"$FIRNC" $SAFE main.fi -o other 2> /dev/null
foreign=$(pack)
mv "$foreign" "$mine"
same foreign $SAFE p.fi; check "foreign pack identical" $?
[ "$(count foreign.log opt 1)" = "0" ]; check "foreign pack = only misses" $?

echo "== 6. parallel builds =="
edit 6
pids=()
for i in 1 2 3 4 5 6 7 8; do "$FIRNC" $SAFE p.fi -o "par$i" 2> "par$i.log" & pids+=($!); done
for p in "${pids[@]}"; do wait "$p"; check "parallel build exits 0" $?; done
FIRN_CACHE_LOG= "$FIRNC" --no-cache $SAFE p.fi -o par.plain 2> /dev/null
for i in 1 2 3 4 5 6 7 8; do cmp -s "par$i" par.plain; check "parallel $i identical" $?; done
[ -z "$(ls cache/objects/.tmp-* 2>/dev/null)" ]; check "no temporary files left" $?

echo "function cache proof: $PASS ok, $FAIL failed"
[ "$FAIL" -eq 0 ]

#!/usr/bin/env bash
# firnc0 and firnc1 have to agree on every contract program: the same ones are
# accepted, and the accepted ones end alike at both ends of the build levels.
# twin_gaps.txt lists the deviations that are known; the gate fails on a new
# one and on a listed one that is gone, so the list can only shrink.
set -u
cd "$(dirname "$0")/../.."
FIRNC=${FIRNC:-$PWD/compiler/target/release/firnc}
export FIRNLIB=$PWD/lib
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT
if [ -z "${FIRNC1:-}" ]; then
    FIRNC1=$WORK/firnc1
    "$FIRNC" bin/firnc1.fi -o "$FIRNC1" || { echo "twin: cannot build firnc1"; exit 1; }
fi

# $1 = compiler, $2 = program, $3 = build level; prints what a user can see
verdict() {
    "$1" "--opt-level=$3" "$2" -o "$WORK/out" > /dev/null 2>&1 || { echo rejected; return; }
    "$WORK/out" > /dev/null 2> "$WORK/err"
    local rc=$?
    # the trace below the first line depends on inlining
    echo "exit $rc $(head -n 1 "$WORK/err")"
    rm -f "$WORK/out"
}

# A proof must not change behaviour: the same run with every check kept. Only
# dev is compared, `#[unchecked]` and release-fast have no checks to keep.
false_proof() { # $1 = compiler, $2 = program, $3 = its normal verdict
    local kept
    kept=$(FIRN_CONTRACT_KEEP_CHECKS=1 verdict "$1" "$2" dev)
    [ "$kept" = "$3" ] || echo "FALSE PROOF $(basename "$1") $(basename "$2" .fi): $3 / kept: $kept" >> "$WORK/unsound"
}

: > "$WORK/unsound"
for program in tests/78[234]*.fi tests/neg/784*.fi; do
    for level in dev release-fast; do
        a=$(verdict "$FIRNC" "$program" "$level")
        b=$(verdict "$FIRNC1" "$program" "$level")
        [ "$a" = "$b" ] || echo "$(basename "$program" .fi) $level"
        if [ "$level" = dev ]; then
            false_proof "$FIRNC" "$program" "$a"
            false_proof "$FIRNC1" "$program" "$b"
        fi
    done
done > "$WORK/gaps"
if [ -s "$WORK/unsound" ]; then
    cat "$WORK/unsound"
    echo "twin: FAIL (dropping proven checks changes a run)"
    exit 1
fi

if diff <(grep -v '^#' tools/contracts/twin_gaps.txt) "$WORK/gaps"; then
    echo "twin: PASS ($(wc -l < "$WORK/gaps") known deviations)"
else
    echo "twin: FAIL ('<' listed but gone, '>' new deviation)"
    exit 1
fi

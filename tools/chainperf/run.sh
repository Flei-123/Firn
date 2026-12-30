#!/usr/bin/env bash
# Gate: an iterator chain costs at most CHAINPERF_MAX percent of the hand written loop, and
# `None` never touches the heap. Instructions are counted (callgrind), not the clock.
set -euo pipefail
cd "$(dirname "$0")/../.."
FIRNC=${FIRNC:-compiler/target/release/firnc}
MAX_PERCENT=${CHAINPERF_MAX:-120}
W=$(mktemp -d)
trap 'rm -rf "$W"' EXIT
export FIRNLIB="$PWD/lib"
ERRORS=0
report() { echo "ERROR: $1"; ERRORS=1; }

build() { # <name> <source> [flags..]
    local name=$1 source=$2
    shift 2
    "$FIRNC" --opt-level=release-fast "$@" "tools/chainperf/$source" -o "$W/$name"
}

instructions() {
    valgrind --tool=callgrind --callgrind-out-file=/dev/null "$W/$1" 2>&1 >/dev/null \
        | awk '/Collected/ { print $NF }'
}

# the body of every function whose name matches $2 in the FIR file $1
bodies() {
    awk -v name="$2" '/^fn @/ { inside = ($2 ~ name) } inside { print } /^}/ { inside = 0 }' "$1"
}

build hand hand.fi
build chain chain.fi
# negative control: without direct closure calls the gate has to go red
build indirect chain.fi --no-pass=closure-spec

expected=$(sed -n 's|^// expect_out: ||p' tools/chainperf/chain.fi)
for program in hand chain indirect; do
    [ "$("$W/$program")" = "$expected" ] || report "$program prints a wrong sum"
done

hand=$(instructions hand)
chain=$(instructions chain)
indirect=$(instructions indirect)
echo "instructions: hand=$hand chain=$chain ($((chain * 100 / hand))%) indirect=$indirect"
[ $((chain * 100)) -le $((hand * MAX_PERCENT)) ] || report "the chain costs more than $MAX_PERCENT% of the loop"
[ $((indirect * 100)) -gt $((hand * MAX_PERCENT)) ] || report "negative control passed: the limit measures nothing"

"$FIRNC" --opt-level=release-fast --emit=fir tools/chainperf/chain.fi > "$W/chain.fir"
main=$(bodies "$W/chain.fir" '^@main\(')
[ -n "$main" ] || report "no main in the FIR"
if grep -qE 'calli|call[^@]*@[A-Za-z0-9_]*__next\(' <<<"$main"; then
    report "a closure or next() call is left in main"
fi

"$FIRNC" --opt-level=dev --emit=fir tools/chainperf/none.fi > "$W/none.fir"
none=$(bodies "$W/none.fir" '^@(opt_none|vec_zero)__')
[ -n "$none" ] || report "no opt_none in the FIR"
if grep -q 'heap_alloc' <<<"$none"; then
    report "opt_none allocates"
fi

[ "$ERRORS" = 0 ] && echo "chainperf: ok"
exit "$ERRORS"

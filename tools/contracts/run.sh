#!/usr/bin/env bash
# Gate for `requires` / `ensures`: a changed contract must not be served from
# the cache, and nothing the prover calls proven may be false at run time.
set -u
cd "$(dirname "$0")/../.."
FIRNC=${FIRNC:-$PWD/compiler/target/release/firnc}
export FIRNLIB=$PWD/lib
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT
export FIRN_CACHE_DIR=$WORK/cache
fail=0

write_program() { # $1 = limit of the contract
    cat > "$WORK/p.fi" <<FI
fn lim(x: u32) -> u32
    requires x < $1
{
    return x
}

fn pick() -> u32 {
    var i: u32 = 0
    while i < 3 {
        i += 1
    }
    return 5
}

fn main() -> i32 {
    var i: u32 = pick()
    if i < 8 {
        return lim(i) as i32
    }
    return 0
}
FI
}

check() { # $1 = limit, $2 = expected exit code
    write_program "$1"
    "$FIRNC" "$WORK/p.fi" -o "$WORK/warm" || { echo "FAIL build (requires x < $1)"; fail=1; return; }
    "$FIRNC" --no-cache "$WORK/p.fi" -o "$WORK/cold" || { echo "FAIL cold build"; fail=1; return; }
    "$WORK/warm" > /dev/null 2>&1
    rc=$?
    [ "$rc" = "$2" ] || { echo "FAIL requires x < $1: exit $rc, expected $2"; fail=1; }
    cmp -s "$WORK/warm" "$WORK/cold" || { echo "FAIL requires x < $1: warm build differs from cold"; fail=1; }
}

check 8 5
check 2 101
check 8 5

FIRNC1=${FIRNC1:-$WORK/firnc1}
if [ ! -x "$FIRNC1" ]; then
    "$FIRNC" bin/firnc1.fi -o "$FIRNC1" || { echo "FAIL cannot build firnc1"; exit 1; }
fi

mkdir "$WORK/fuzz"
python3 tools/contracts/fuzz.py "$FIRNC" "$FIRNC1" "$WORK/fuzz" "${CONTRACT_FUZZ_PROGRAMS:-100}" || fail=1
FIRNC=$FIRNC FIRNC1=$FIRNC1 bash tools/contracts/twin.sh || fail=1
[ "$fail" = 0 ] && echo "contracts: PASS" || echo "contracts: FAIL"
exit "$fail"

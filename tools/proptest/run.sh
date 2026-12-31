#!/usr/bin/env bash
# tools/proptest/run.sh -- gate of the property tests (docs/PROPERTY-TESTS.md):
# known bugs shrink to the known smallest input, true properties stay green,
# a printed replay gives the same case again, contracts are their own test.
#
# Usage:  bash tools/proptest/run.sh
set -uo pipefail
cd "$(dirname "$0")/../.."
ROOT=$(pwd)
FIRNC=${FIRNC:-$ROOT/compiler/target/release/firnc}
FC1=${FIRNC1:-$ROOT/.firnc1}
export FIRNLIB="$ROOT/lib"
CASES=tools/proptest/cases

TMPD=$(mktemp -d)
trap 'rm -rf "$TMPD"' EXIT

PASS=0
FAIL=0
ok() { PASS=$((PASS + 1)); }
bad() {
    FAIL=$((FAIL + 1))
    echo "  FAIL  $1"
}
eq() { # got want what
    if [ "$1" = "$2" ]; then ok; else bad "$3 -- got '$1', expected '$2'"; fi
}
has() { # file text what
    if grep -qF -- "$2" "$1"; then ok; else bad "$3 -- '$2' is missing"; fi
}
report() { python3 -I "$ROOT/tools/proptest/report.py" "$@"; }

# Runs the tests of one case file; $1 = report name, $2 = source, rest = flags.
run_cases() {
    local out=$TMPD/$1 source=$2
    shift 2
    "$FIRNC" --test "$@" -o "$out.bin" "$source" > "$out.json" 2> "$out.err"
}

check_minimal() { # report name, table
    local name want
    while IFS=$'\t' read -r name want; do
        eq "$(report "$TMPD/$1.json" input "$name")" "$want" "$1: $name shrinks to its smallest input"
    done < "$2"
}

# 1. known bugs shrink to the known smallest input, with more than one seed
for seed in 1 99; do
    run_cases "bugs$seed" $CASES/bugs.fi --test-seed=$seed
    eq $? 1 "bugs, seed $seed: exit code"
    check_minimal "bugs$seed" $CASES/bugs.minimal
    has "$TMPD/bugs$seed.json" "stack overflow" "bugs, seed $seed: a blown stack is one failed input"
    eq "$(report "$TMPD/bugs$seed.json" status runs_after_the_crashes)" pass "bugs: the run goes on"
done

# 2. negative control: true properties stay green
run_cases correct $CASES/correct.fi --test-cases=200
eq $? 0 "correct properties: exit code"
has "$TMPD/correct.json" '"failed":0' "correct properties stay green"

# 3. replay: the printed key gives the same case, twice
for name in sum_is_small no_long_vec boxes_are_thin trees_are_flat; do
    key=$(report "$TMPD/bugs1.json" replay "$name")
    want=$(report "$TMPD/bugs1.json" input "$name")
    for round in 1 2; do
        run_cases "replay$round" $CASES/bugs.fi --test-replay="$key"
        eq "$(report "$TMPD/replay$round.json" input "$name")" "$want" "replay $round of $key"
    done
    eq "$(report "$TMPD/replay1.json" reason "$name")" "$(report "$TMPD/replay2.json" reason "$name")" \
        "replay of $key is deterministic"
done
run_cases replay_unknown $CASES/bugs.fi --test-replay=no_such_property:1
has "$TMPD/replay_unknown.err" "no property called 'no_such_property'" "an unknown replay name is refused"

# 4. the same seed gives the same run
run_cases again $CASES/bugs.fi --test-seed=99
for name in sum_is_small no_x_in_text trees_are_flat; do
    eq "$(report "$TMPD/again.json" reason "$name")" "$(report "$TMPD/bugs99.json" reason "$name")" \
        "seed 99 repeats $name"
done

# 5. the time limit holds per input and the hanging input is named
run_cases hang $CASES/hang.fi --test-limit=1
eq "$(report "$TMPD/hang.json" input never_returns)" "x = 0" "hang: smallest input"
has "$TMPD/hang.json" "time limit exceeded" "hang: reason"

# 6. contracts are tested without a written test, and only when asked for
run_cases contracts $CASES/contracts.fi --test-contracts
eq $? 1 "contracts: exit code"
check_minimal contracts $CASES/contracts.minimal
for name in clamp largest; do
    eq "$(report "$TMPD/contracts.json" status $name)" pass "contracts: $name holds"
done
has "$TMPD/contracts.json" "property gave up" "contracts: an unsatisfiable requires is not green"
has "$TMPD/contracts.err" "skipped 'counted'" "contracts: impure functions are listed"
has "$TMPD/contracts.err" "is not pure" "contracts: the reason for impurity is said"
has "$TMPD/contracts.err" "skipped 'through_pointer'" "contracts: raw pointers are listed"
has "$TMPD/contracts.err" "skipped 'same'" "contracts: generics are listed"
key=$(report "$TMPD/contracts.json" replay average)
run_cases contracts_replay $CASES/contracts.fi --test-contracts --test-replay="$key"
eq "$(report "$TMPD/contracts_replay.json" input average)" "a = 1, b = 4294967295" "contracts: replay"
printf 'fn wrong(x: u32) -> u32\n    ensures result != 5\n{\n    return x\n}\n#[test]\nfn written() {}\n' > "$TMPD/plain.fi"
run_cases contracts_off "$TMPD/plain.fi"
eq $? 0 "a normal test run leaves contracts alone"
eq "$(report "$TMPD/contracts_off.json" status wrong)" missing "no contract case without the flag"
run_cases contracts_fast $CASES/contracts.fi --test-contracts --opt-level=release-fast
has "$TMPD/contracts_fast.err" "needs run-time checks" "release-fast is refused, it checks nothing"

# 7. Windows has no fork: said, not silently passed
run_cases windows $CASES/correct.fi --target=x86_64-windows --no-run
has "$TMPD/windows.err" "skipped 'addition_commutes': it needs fork" "windows: skips are named"

# 8. firnc1 takes the same sources (it has no test runner of its own)
if [ -x "$FC1" ]; then
    printf 'fn main() -> i32 {\n    return 0\n}\n' > "$TMPD/tail.fi"
    cat $CASES/correct.fi "$TMPD/tail.fi" > "$TMPD/stage1.fi"
    "$FC1" "$TMPD/stage1.fi" -o "$TMPD/stage1.out" > "$TMPD/stage1.log" 2>&1
    eq $? 0 "firnc1 compiles a file with property tests"
else
    echo "  note  no firnc1 at $FC1, its check is skipped"
fi

echo "proptest: $PASS passed, $FAIL failed"
[ "$FAIL" -eq 0 ]

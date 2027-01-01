#!/usr/bin/env bash
# tools/hygiene/check.sh -- cheap repository guards (r574).
#   1. lib/firnc1/gctext.fi must equal what tools/gen_gctext.sh produces
#      from lib/gc/*.fi (a stale file once broke fixpoint.sh).
#      Same for lib/firnc1/gcnames.fi from lib/gc/runtime_names.txt.
#   2. No NEW duplicate test numbers in tests/ (numbers listed in
#      tools/hygiene/known_dup_testnums.txt are grandfathered).
#   3. docs/LIBS.md (the generated lib/ index) stays out of git: every branch
#      that touched lib/ rewrote it and conflicted with every other one.
#   4. Generated sources must equal their generators' output
#      (tools/strlib/expand.py --check, lib/rc/gen_tests.sh --check).
#   5. No hand-written spin lock in lib/: thread_lock and std.sync sleep on a
#      futex and tell the collector, a `while __atomic_swap` loop does neither.
#   6. No `grep -q` behind a pipe in a script with `pipefail`: it leaves at the first
#      match, the producer dies of SIGPIPE and the check is red now and then.
#   7. No test that prints FAIL and still exits 0 (silent_fail.py).
#   8. Minecraft gates on a flat world switch structures off: with a random seed a
#      village stands on the test field now and then.
# Exit 0 = clean, 1 = a guard struck. Usage: bash tools/hygiene/check.sh
set -uo pipefail
cd "$(dirname "$0")/../.."
rc=0
T=$(mktemp -d)
trap 'rm -rf "$T"' EXIT

bash tools/gen_gctext.sh "$T/gctext.fi" >/dev/null
if ! cmp -s "$T/gctext.fi" lib/firnc1/gctext.fi; then
    echo "HYGIENE: lib/firnc1/gctext.fi is stale -- run: bash tools/gen_gctext.sh (and cargo build)"
    rc=1
fi

bash tools/gen_nogctext.sh "$T/nogctext.fi" >/dev/null
if ! cmp -s "$T/nogctext.fi" lib/firnc1/nogctext.fi; then
    echo "HYGIENE: lib/firnc1/nogctext.fi is stale -- run: bash tools/gen_nogctext.sh (and cargo build)"
    rc=1
fi

bash tools/gen_gcnames.sh "$T/gcnames.fi" >/dev/null
if ! cmp -s "$T/gcnames.fi" lib/firnc1/gcnames.fi; then
    echo "HYGIENE: lib/firnc1/gcnames.fi is stale -- run: bash tools/gen_gcnames.sh"
    rc=1
fi

ls tests | grep -E '^[0-9]+_' | grep -vE '\.test$' | sed -E 's/_.*//' | sort | uniq -d > "$T/dups"
sort tools/hygiene/known_dup_testnums.txt > "$T/known"
NEW=$(comm -23 "$T/dups" "$T/known")
if [ -n "$NEW" ]; then
    for n in $NEW; do
        echo "HYGIENE: duplicate test number $n: $(ls tests | grep -E "^${n}_" | tr '\n' ' ')"
    done
    echo "HYGIENE: rename to a free number (ls tests | sed -E 's/_.*//' | sort -u | tail)"
    rc=1
fi
python3 -I tools/hygiene/silent_fail.py || rc=1
for f in $(grep -rlE 'level-type=(minecraft\\*:)?flat' tools/mc tools/mcclient tools/mcgen --include='*.sh'); do
    grep -q generate-structures "$f" && continue
    echo "HYGIENE: $f: flat test world without generate-structures=false"
    rc=1
done
# Grandfathered entries that are no longer duplicates should be dropped.
GONE=$(comm -13 "$T/dups" "$T/known")
[ -n "$GONE" ] && echo "HYGIENE: note: resolved, remove from known_dup_testnums.txt: $(echo $GONE)"

if git ls-files --error-unmatch docs/LIBS.md >/dev/null 2>&1; then
    echo "HYGIENE: docs/LIBS.md is generated, do not commit it -- run: git rm --cached docs/LIBS.md"
    rc=1
fi

EXPAND_OUT=$(python3 tools/strlib/expand.py --check 2>&1) || { echo "HYGIENE: $EXPAND_OUT"; echo "HYGIENE: run: python3 tools/strlib/expand.py --all"; rc=1; }
GEN_OUT=$(bash lib/rc/gen_tests.sh --check 2>&1) || { echo "HYGIENE: $GEN_OUT"; echo "HYGIENE: run: bash lib/rc/gen_tests.sh"; rc=1; }

HEAP_OUT=$(python3 tools/lint/heap_gc_fields.py 2>&1) || { echo "HYGIENE: $HEAP_OUT"; echo "HYGIENE: root the struct with gc_track[T] (or fix it), see tools/lint/heap_gc_fields.py"; rc=1; }
HEAP_TEST_OUT=$(bash tools/lint/heap_gc_fields_test.sh 2>&1) || { echo "HYGIENE: $HEAP_TEST_OUT"; rc=1; }

SPIN=$(grep -rnE 'while +__atomic_swap\(' lib --include='*.fi' | grep -v '^lib/gc/')
if [ -n "$SPIN" ]; then
    echo "HYGIENE: hand-written spin lock, use thread_lock or std.sync:"
    echo "$SPIN"
    rc=1
fi

EARLY=$(git ls-files -z '*.sh' | xargs -0 grep -l 'pipefail' |
    xargs grep -nE '(^|[^|])\| *grep +(-[a-zA-Z]+ +)*-[a-zA-Z]*q')
if [ -n "$EARLY" ]; then
    echo "HYGIENE: 'grep -q' behind a pipe under pipefail, write 'grep >/dev/null -c':"
    echo "$EARLY"
    rc=1
fi

[ $rc = 0 ] && echo "HYGIENE: ok"
exit $rc

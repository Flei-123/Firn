#!/usr/bin/env bash
# tools/types_compare.sh -- memory layout and calling convention:
# `lib/firnc1/types.fi` against `compiler/src/types.rs` + `abi.rs`.
#
# WHY THIS IS CHECKED SEPARATELY: layout and ABI are the places where
# a compiler goes wrong SILENTLY. One field offset off, one aggregate in
# registers instead of in memory -- the program runs, only wrongly. Putting two
# independent implementations against each other finds more here than any
# invented test case.
#
# What is compared is `firnc0 --emit=layout` against `bin/layoutdump.fi`:
# per struct the size, the alignment and every field offset, per function the
# System V class of every argument and of the return value including `sret`.
set -uo pipefail
cd "$(dirname "$0")/.."
. tools/testkit/parallel.sh
. tools/testkit/reject.sh
# A temp directory of its own per run: two simultaneous runs (e.g. the main
# repo and a worktree) otherwise used THE SAME /tmp files and
# overwrote each other's comparison output -- which looked like a
# real difference (round 41).
TMPD=$(mktemp -d)
trap 'rm -rf "$TMPD"' EXIT

FIRNC=compiler/target/release/firnc
DUMP=${LAYOUTDUMP:-./.layoutdump}

# Rebuild when the dump binary is missing OR sources are younger
if [ ! -x "$DUMP" ] || [ -n "$(find bin lib/firnc1 -name '*.fi' -newer "$DUMP" -print -quit)" ]; then
    rm -f "$DUMP"
    "$FIRNC" bin/layoutdump.fi -o "$DUMP" || exit 1
fi

same=0
different=0
rejected=0
noncore=0
skipped=0
invalid=0
with_structs=0
first=""
differing=""

compare_one() {
    local f=$1 TMPD=$2
    # r664: `// firnc1_skip: <why>` in the first lines = a stage-0-only feature (not yet in firnc1).
    if head -n 3 "$f" | grep >/dev/null -c '^// firnc1_skip'; then
        echo "+skipped 1"
        return 0
    fi
    if ! "$FIRNC" --emit=layout "$f" > "$TMPD"/typv_a.txt 2>/dev/null; then
        echo "+skipped 1"
        return 0
    fi
    "$DUMP" "$f" > "$TMPD"/typv_b.txt 2>/dev/null
    rc=$?
    if [ "$rc" -eq 3 ]; then
        echo "+noncore 1"
        return 0
    fi
    grep -q '^  (struct' "$TMPD"/typv_a.txt && echo "+with_structs 1"
    if [ "$rc" -eq 0 ] && cmp -s "$TMPD"/typv_a.txt "$TMPD"/typv_b.txt; then
        echo "+same 1"
    elif rejected_by_both "$rc" "$f"; then
        echo "+rejected 1"
    elif head -n 3 "$f" | grep >/dev/null -c '^// diff: neg'; then
        echo "+invalid 1"
    else
        echo "+different 1"
        echo "!differing $f (rc=$rc)"
    fi
    return 0
}
par_compare compare_one < <(find tests lib bin bench -name '*.fi' -not -type l -not -path 'tests/stable/*' | sort)

echo "SAME:          $same"
echo "DIFFERENT:     $different"
echo "BOTH REJECT:   $rejected"
echo "WITH STRUCTS:  $with_structs  (a real layout is at stake there)"
echo "NOT CORE:      $noncore"
echo "SKIPPED:       $skipped"
echo "INVALID:       $invalid  (declared negative and layouts differ: the layout of a rejected program is undefined)"
if [ -n "$first" ]; then
    echo "first deviation: $first"
    printf "  all differing files:$differing\n"
    ff=${first%% *}
    diff <("$FIRNC" --emit=layout "$ff" 2>/dev/null) <("$DUMP" "$ff" 2>/dev/null) | head -12
    exit 1
fi
exit 0

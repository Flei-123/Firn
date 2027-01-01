#!/usr/bin/env bash
# tools/neg_compare.sh -- the diagnostics of firnc1 against those of firnc0, over every
# negative test (a file with `// expect_error:`). Compared is the first error line (code
# and text) and its location.
#
# The number of deviations is a ratchet (tools/neg_compare.max): it may only go down.
# NEG_VERBOSE=1 lists every deviation with both messages; FIRNC1=<binary> skips the build.
set -uo pipefail
cd "$(dirname "$0")/.."
. tools/testkit/parallel.sh
export FIRNLIB="$PWD/lib"

FIRNC=${FIRNC:-compiler/target/release/firnc}
LIMIT_FILE=tools/neg_compare.max
TMPD=$(mktemp -d)
trap 'rm -rf "$TMPD"' EXIT

if [ -z "${FIRNC1:-}" ]; then
    FIRNC1=$TMPD/firnc1
    "$FIRNC" --opt-level=release-fast bin/firnc1.fi -o "$FIRNC1" || exit 2
fi

# The first error line and the first location after it; empty for an accepted program.
headline() { # <output file>
    awk '/^error/ && msg == "" { msg = $0; next }
         msg != "" && /^ *--> / { sub(/^ *--> /, ""); print msg " @ " $0; done = 1; exit }
         END { if (msg != "" && !done) print msg }' "$1"
}

same=0
different=0
accepted=0
skipped=0
differing=""
first=""

compare_one() {
    local f=$1 dir=$2 args rc0=0 rc1=0 a b
    args=$(sed -n '2s|^// args: ||p' "$f")
    # Unquoted on purpose: one word per flag.
    timeout 120 "$FIRNC" $args "$f" -o "$dir/a" > "$dir/out0" 2>&1 || rc0=$?
    if [ "$rc0" -eq 0 ]; then
        echo "+skipped 1"
        return 0
    fi
    timeout 120 "$FIRNC1" $args "$f" -o "$dir/b" > "$dir/out1" 2>&1 || rc1=$?
    a=$(headline "$dir/out0")
    b=$(headline "$dir/out1")
    if [ "$rc1" -ne 0 ] && [ "$a" = "$b" ]; then
        echo "+same 1"
        return 0
    fi
    [ "$rc1" -ne 0 ] || { echo "+accepted 1"; b="(accepted)"; }
    echo "+different 1"
    if [ -n "${NEG_VERBOSE:-}" ]; then
        printf 'DIFF %s\n  c0: %s\n  c1: %s\n' "$f" "$a" "${b:-(rc=$rc1, no message)}"
    fi
}
par_compare compare_one < <(grep -rlI --include='*.fi' '^// *expect_error:' lib tests tools | sort)

limit=$(cat "$LIMIT_FILE")
echo "SAME:      $same"
echo "DIFFERENT: $different  (of them accepted by firnc1: $accepted)"
echo "SKIPPED:   $skipped  (firnc0 accepts the file with these flags)"
echo "LIMIT:     $limit"
if [ "$different" -gt "$limit" ]; then
    echo "more deviations than allowed; NEG_VERBOSE=1 lists them"
    exit 1
fi
[ "$different" -eq "$limit" ] || echo "lower $LIMIT_FILE to $different"

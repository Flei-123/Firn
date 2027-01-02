#!/usr/bin/env bash
# Compares the failures of a gate run with known_red.txt. The list may only shrink:
# a new line in it, or a listed check that passes again, fails the gate as well.
# Usage: verdict.sh <log dir> <check> ...
set -uo pipefail
cd "$(dirname "$0")/../.."
logs=$1
shift
KNOWN=tools/gate/known_red.txt
T=$(mktemp -d)
trap 'rm -rf "$T"' EXIT

ids() { grep -v '^#' | awk 'NF { print $1 }' | LC_ALL=C sort -u; }
ids < "$KNOWN" > "$T/known"
cat "$logs"/*.red 2>/dev/null | ids > "$T/red"

# Only the entries of the checks that ran can be called fixed.
for check in "$@"; do
    # A check that failed as a whole (timeout, crash) proves nothing about its entries.
    grep -qxF "$check" "$T/red" && continue
    grep -E "^$check(:|$)" "$T/known"
done | LC_ALL=C sort -u > "$T/known_ran"

LC_ALL=C comm -23 "$T/red" "$T/known" > "$T/new"
LC_ALL=C comm -13 "$T/red" "$T/known_ran" > "$T/fixed"
: > "$T/grown"
if git show origin/main:"$KNOWN" > "$T/main" 2>/dev/null; then
    ids < "$T/main" | LC_ALL=C comm -13 - "$T/known" > "$T/grown"
fi

report() {   # $1 = file, $2 = headline
    [ -s "$1" ] || return 0
    echo "$2"
    sed 's/^/  /' "$1"
}
# Known gaps a check wants seen on green runs too.
grep -h '^OPEN ' "$logs"/*.log 2>/dev/null | sort -u
report "$T/new" "NEW RED (logs: $logs):"
report "$T/fixed" "GREEN AGAIN, remove these lines from $KNOWN:"
report "$T/grown" "ADDED to $KNOWN compared with origin/main (the list may only shrink):"
for id in $(cat "$T/new"); do
    echo "--- ${id%%:*}"
    grep -E 'FAIL|rror' "$logs/${id%%:*}.log" | head -5
done
echo "known red, still red: $(LC_ALL=C comm -12 "$T/red" "$T/known" | wc -l)"
if [ -s "$T/new" ] || [ -s "$T/fixed" ] || [ -s "$T/grown" ]; then
    echo "GATE FAIL"
    exit 1
fi
echo "GATE PASS"

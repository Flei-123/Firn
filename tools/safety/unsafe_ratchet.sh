#!/usr/bin/env bash
# Red when a lib/ directory has more raw pointer sites outside `unsafe` than recorded.
# usage: unsafe_ratchet.sh [--update]
# env: FIRNC, JOBS (see unsafe_audit.sh)
set -u
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
BASELINE=$ROOT/tools/safety/unsafe_baseline.txt
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT

AUDIT_BY_DIR=1 bash "$ROOT/tools/safety/unsafe_audit.sh" >"$WORK/table" || exit 2
awk '$1 ~ /^lib\// {print $1, $2}' "$WORK/table" | sort >"$WORK/now"
total() { awk '{s += $2} END {print s + 0}' "$1"; }

if [ "${1:-}" = "--update" ]; then
    cp "$WORK/now" "$BASELINE"
    echo "baseline written: $(total "$BASELINE") open sites"
    exit 0
fi

# An audit that sees nothing must not pass: the fixture has raw pointer sites.
canary=$("${FIRNC:-$ROOT/compiler/target/release/firnc}" --emit=asm --unsafe=warn \
    "$ROOT/tools/safety/unsafe/outside.fi" -o "$WORK/canary.s" 2>&1 | grep -c 'warning\[')
if [ "$canary" -eq 0 ]; then
    echo "FAIL the compiler reports no raw pointer sites at all"
    exit 1
fi

awk 'FILENAME == ARGV[1] {base[$1] = $2; next}
     $2 > base[$1] + 0 {printf "FAIL %s: %d open sites, baseline %d\n", $1, $2, base[$1]; bad = 1}
     $2 < base[$1] + 0 {printf "note %s: %d open sites, baseline %d (run --update)\n", $1, $2, base[$1]}
     END {exit bad}' "$BASELINE" "$WORK/now" || exit 1
echo "ok   unsafe ratchet: $(total "$WORK/now") open sites, no directory rose"

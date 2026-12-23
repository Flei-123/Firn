#!/usr/bin/env bash
# Runs ONE test program (every build level, or the negative check) and prints
# only its failures, so that a caller may fan out with `xargs -P`.
# Usage: run_one.sh <file.fi>   (env: FIRNC, WORK, FIRNLIB; cwd = repository root)
#        TEST_LEVELS picks build levels of positive programs (default: all four)
set -uo pipefail
status=0
ok() { :; }
bad() { status=1; echo "  FAIL  $1"; }
. "$(dirname "$0")/cases.sh"
# Programs of different folders share base names; each gets its own directory.
WORK=$WORK/$(printf '%s' "$1" | tr '/' '_')
mkdir -p "$WORK"
case "$1" in
    tests/neg/*) run_neg_case "$1" ;;
    *) for mode in ${TEST_LEVELS:-opt noopt devfast safe}; do run_case "$1" "$mode"; done ;;
esac
rm -rf "$WORK"
exit "$status"

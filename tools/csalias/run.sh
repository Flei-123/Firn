#!/usr/bin/env bash
set -uo pipefail
cd "$(dirname "$0")/../.."
export FIRNLIB="$(pwd)/lib"
FIRNC=${FIRNC:-compiler/target/release/firnc}
FIRNC1=${FIRNC1:-}
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT
failed=0
checked=0
run_case() {
    local compiler=$1 name=$2 input=$3 want_out=$4 want_code=$5 want_err=$6
    "$compiler" "tools/csalias/cases/$name.fi" -o "$WORK/prog" > "$WORK/build.log" 2>&1 || { echo "FAIL build $name ($compiler)"; head -5 "$WORK/build.log"; failed=$((failed + 1)); return; }
    local got code err
    got=$(printf '%b' "$input" | "$WORK/prog" 2> "$WORK/err.txt")
    code=$?
    # the call stack behind a panic message is the business of tools/panicstack
    err=$(grep -vE '^  (at|\.\.\.) ' "$WORK/err.txt")
    checked=$((checked + 1))
    if [ "$got" != "$(printf '%b' "$want_out")" ] || [ "$code" != "$want_code" ] || [ "$err" != "$want_err" ]; then
        echo "FAIL $name ($compiler): out='$got' code=$code err='$err'"
        failed=$((failed + 1))
    fi
}
for compiler in "$FIRNC" ${FIRNC1:+"$FIRNC1"}; do
    run_case "$compiler" sum_stdin "2\n4\n5\n" "9" 0 ""
    run_case "$compiler" sum_stdin "2\n4\nxyz\n" "" 101 "invalid integer: 'xyz'"
    run_case "$compiler" console_echo "5\n" "n=5\nsq=25" 0 ""
done
echo "csalias stdin cases: $checked run, $failed failed"
[ "$failed" = 0 ]

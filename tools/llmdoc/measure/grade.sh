#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0
set -uo pipefail
cd "$(dirname "$0")/../../.."
DIR=${1:?usage: grade.sh DIR_WITH_task1.fi_to_task10.fi}
export FIRNLIB=$PWD/lib
FIRNC=${FIRNC:-compiler/target/release/firnc}
INPUT_FILE=/tmp/firn-llmdoc-measure-in.txt
W=$(mktemp -d "${TMPDIR:-/tmp}/firn-llmdoc-measure.XXXXXX")
trap 'rm -rf "$W" "$INPUT_FILE"' EXIT
printf 'alpha beta\ngamma\n\ndelta epsilon zeta\n' > "$INPUT_FILE"
WANT=(
"Hello, Firn!"
"lines=4 words=6"
"firn 4"
$'1 2 3 5 8 9\n2 8'
"12 14"
$'5\ndiv by zero'
"ok"
"500500"
"status=0"
)

run_task() {
    local n=$1 source=$2
    [ -f "$source" ] || { echo "missing"; return 1; }
    if ! timeout 60 "$FIRNC" --opt-level=release-safe "$source" -o "$W/t$n" > "$W/e$n" 2>&1; then
        echo "compile: $(grep -m1 error "$W/e$n" | cut -c1-90)"
        return 1
    fi
    if [ "$n" -eq 10 ]; then
        [ "$(echo 21 | timeout 10 "$W/t$n" 2>/dev/null)" = "42" ] && [ "$(echo abc | timeout 10 "$W/t$n" 2>/dev/null)" = "invalid" ] && return 0
    else
        [ "$(timeout 10 "$W/t$n" 2>/dev/null < /dev/null)" = "${WANT[$((n - 1))]}" ] && return 0
    fi
    echo "wrong output"
    return 1
}

PASS=0
for n in $(seq 1 10); do
    if why=$(run_task "$n" "$DIR/task$n.fi"); then
        PASS=$((PASS + 1))
        echo "task$n PASS"
    else
        echo "task$n FAIL $why"
    fi
done
COMPILED=$(find "$W" -maxdepth 1 -name "t[0-9]*" | wc -l)
echo "compiled=$COMPILED/10 pass=$PASS/10"

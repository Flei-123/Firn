#!/usr/bin/env bash
# Proof that skipping is sound: after each edit the affected test MUST run, and its verdict
# must equal the one of --all. One test that is red with --all and was skipped is a red gate.
# Usage: bash tools/testskip/gate.sh   (env: FIRNC)
set -uo pipefail
cd "$(dirname "$0")/../.."
REPO=$PWD
FIRNC=${FIRNC:-$REPO/compiler/target/release/firnc}
unset TESTSKIP TESTSKIP_ALL TESTSKIP_ACTIVE TESTSKIP_STATS TESTSKIP_SAY_FD
command -v strace >/dev/null || { echo "testskip gate: strace is missing, nothing can be skipped"; exit 0; }
[ -r "${TESTSKIP_HOME:-/root/jarvis/tools/testskip}/skip.sh" ] ||
    { echo "testskip gate: the shared skipper is not on this machine, nothing is skipped"; exit 0; }

D=$(mktemp -d)
trap 'rm -rf "${D:?}"' EXIT
export TESTSKIP_DIR=$D/store FIRN_CACHE_DIR=$D/cache
. "$REPO/tools/testskip/skip.sh"

fails=0
checks=0
check() {   # $1 = description, rest = condition
    checks=$((checks + 1))
    "${@:2}" || { echo "FAIL $1"; fails=$((fails + 1)); }
}

# --- a stage script with every kind of input ----------------------------------
P=$D/project
mkdir -p "$P/bin1" "$P/bin2" "$P/lib/util" "$P/src"
printf 'export { answer }
fn answer() -> i64 {\n    return 42\n}\n' > "$P/lib/util/helper.fi"
printf 'import util.helper\n\nfn main() -> i32 {\n    return helper.answer() as i32\n}\n' > "$P/src/main.fi"
echo 7 > "$P/data.txt"
echo 49 > "$P/expected.txt"
printf 'add() { echo $(($1 + $2)); }\n' > "$P/helper.sh"
printf '#!/bin/sh\necho 0\n' > "$P/bin2/mytool"
chmod +x "$P/bin2/mytool"
cat > "$P/stage.sh" <<'EOF'
set -u
. ./helper.sh
T=$(mktemp -d)
trap 'rm -rf "$T"' EXIT
FIRNLIB=$PWD/lib "$FIRNC" ${FLAGS:-} -o "$T/main" src/main.fi || exit 1
"$T/main"
code=$?
extra=$(mytool)
[ "$(add "$(add "$code" "$(cat data.txt)")" "$extra")" = "$(cat expected.txt)" ]
EOF
export FIRNC
export PATH=$P/bin1:$P/bin2:$PATH
cd "$P" || exit 1

stage() {   # sets OUT and RC
    OUT=$(testskip_run bash stage.sh "$@" 2>&1)
    RC=$?
}
skipped() { case $OUT in *"skipped, unchanged since"*) return 0 ;; *) return 1 ;; esac; }
ran() { ! skipped; }

stage
check "first run is green: $OUT" [ "$RC" -eq 0 ]
stage
check "unchanged inputs are skipped: $OUT" skipped
TESTSKIP_ALL=1 stage
check "--all runs the unchanged test" ran

# edit <description> <file> <new content>: the test must run and agree with --all, then undo.
edit() {
    local what=$1 file=$2 saved="" all_rc existed=0
    [ -e "$file" ] && { existed=1; saved=$(cat "$file"); }
    mkdir -p "$(dirname "$file")"
    printf '%s\n' "$3" > "$file"
    [ "$existed" -eq 1 ] || chmod +x "$file"
    stage
    check "$what: the test runs" ran
    local rc=$RC
    TESTSKIP_ALL=1 stage
    all_rc=$RC
    check "$what: same verdict as --all ($rc against $all_rc)" [ "$rc" -eq "$all_rc" ]
    check "$what: the edit turns the test red" [ "$all_rc" -ne 0 ]
    if [ "$existed" -eq 1 ]; then printf '%s\n' "$saved" > "$file"; else rm -f "$file"; fi
    stage
    check "$what: skipped again after undoing it" skipped
}

edit "library module" lib/util/helper.fi 'export { answer }
fn answer() -> i64 {
    return 41
}'
edit "data file" data.txt 8
edit "helper script" helper.sh 'add() { echo $(($1 + $2 + 1)); }'
edit "expectation" expected.txt 50
edit "new file that shadows an import" src/util/helper.fi 'export { answer }
fn answer() -> i64 {
    return 1
}'
edit "new tool version" bin2/mytool '#!/bin/sh
echo 1'
edit "new tool earlier in PATH" bin1/mytool '#!/bin/sh
echo 2'

FLAGS=--no-opt stage
check "a new compiler flag runs the test" ran
FLAGS=--no-such-flag stage
check "a flag the compiler rejects is red" [ "$RC" -ne 0 ]
FLAGS=--no-such-flag stage
check "a red run is never recorded" ran
stage other-argument
check "a new argument runs the test" ran

for rec in "$TESTSKIP_DIR"/*/*; do echo garbage >> "$rec"; done
stage
check "a damaged record runs the test" ran

# --- test programs: the built binary and what it reads ------------------------
cat > "$P/reader.fi" <<'EOF'
// expect_exit: 1
import std.fs

fn main() -> i32 {
    if fs.exists("input.dat") {
        return 0
    }
    return 1
}
EOF
export WORK=$D/work
mkdir -p "$WORK"
export TESTSKIP_STATS=$D/stats
PASSED=0
RED=0
ok() { PASSED=$((PASSED + 1)); }
bad() { RED=$((RED + 1)); }
. "$REPO/tools/testcases/cases.sh"
# The standard library of the repository again: the fixture above had its own.
export FIRNLIB=$REPO/lib
program() {   # sets SKIPPED and RED
    : > "$TESTSKIP_STATS"
    RED=0
    run_case reader.fi devfast
    set +e
    SKIPPED=$(grep -c '^skip' "$TESTSKIP_STATS")
}

program
check "test program is green" [ "$RED" -eq 0 ]
program
check "unchanged test program is skipped" [ "$SKIPPED" -eq 1 ]
: > input.dat
program
check "a file the program probed for now exists: it runs" [ "$SKIPPED" -eq 0 ]
check "and it is red, as with --all" [ "$RED" -eq 1 ]
rm input.dat
sed -i '1s/1$/2/' reader.fi
program
check "a new expectation runs the program" [ "$SKIPPED" -eq 0 ]

# A skipped section prints none of its report lines; a bare grep for them would end the whole stage.
bare_greps() { grep -nE '^[[:space:]]*grep ' "$REPO/test.sh" | grep -vE '\|\| (true|:)'; }
check "test.sh reads report lines with show_lines: $(bare_greps | head -3)" [ -z "$(bare_greps)" ]

echo "testskip gate: $((checks - fails))/$checks checks passed"
[ "$fails" -eq 0 ]

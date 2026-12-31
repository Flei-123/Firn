#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0
# tools/testcache/run.sh -- `--test` runs only what a change can have altered (r1869).
set -uo pipefail
cd "$(dirname "$0")/../.."
ROOT=$PWD
. tools/testkit/firnc.sh
. tools/testkit/testkit.sh
tk_tmpdir testcache
export FIRNLIB=$ROOT/lib FIRN_CACHE_DIR=$D/cache FIRN_CACHE=$D/run

cat > "$D/math.fi" <<'EOF'
fn double(x: i64) -> i64 { return x * 2 }
EOF
cat > "$D/pure_test.fi" <<'EOF'
import std.testkit
import math

#[test]
fn doubles() {
    testkit.assert_eq_i64(math.double(21), 42)
}
EOF
cat > "$D/file_test.fi" <<'EOF'
import std.fs
import std.testkit

#[test]
fn reads_the_answer() {
    var text: str = fs.read_text("answer.txt") catch ""
    testkit.assert_true(text == "42", "answer")
}
EOF
printf 42 > "$D/answer.txt"

# runs a test file; sets `out`, `rc` and `ran` (yes: the binary was started)
run() {
    out=$(cd "$D" && "$FIRNC" "${2:---test}" --format=tap "$1" 2>&1)
    rc=$?
    case $out in *"not run again"*) ran=no ;; *) ran=yes ;; esac
}
expect() { # expect "label" file want_ran want_rc [flag]
    run "$2" "${5:-}"
    if [ "$ran/$rc" = "$3/$4" ]; then ok "$1"; else bad "$1 (ran=$ran rc=$rc: $(tail -3 <<<"$out"))"; fi
}

expect "first run of a pure test runs it" pure_test.fi yes 0
expect "unchanged: not run again" pure_test.fi no 0
case $out in *"ok 1 - doubles"*) ok "the report of the green run is printed again" ;; *) bad "report missing: $out" ;; esac
expect "--test-all runs it" pure_test.fi yes 0 --test-all
printf '// a comment\n' >> "$D/math.fi"
expect "a changed comment gives the same binary: not run again" pure_test.fi no 0
sed -i 's/x \* 2/x * 3/' "$D/math.fi"
expect "a changed import runs it and fails" pure_test.fi yes 1
expect "a red run is never remembered" pure_test.fi yes 1
sed -i 's/x \* 3/x * 2/' "$D/math.fi"
expect "back to the green sources: not run again" pure_test.fi no 0

expect "a test that reads a file runs" file_test.fi yes 0
expect "a test that reads a file runs every time" file_test.fi yes 0
printf 41 > "$D/answer.txt"
expect "so a changed data file is seen" file_test.fi yes 1

# the fastest of five: the bound is about the work, not about a loaded machine
best=999999
for _ in 1 2 3 4 5; do
    start=${EPOCHREALTIME/./}
    run pure_test.fi
    us=$((${EPOCHREALTIME/./} - start))
    [ "$us" -lt "$best" ] && best=$us
done
if [ "$best" -lt 100000 ]; then ok "unchanged takes under 0.1 s (${best} us)"; else bad "unchanged takes ${best} us"; fi

tk_summary testcache

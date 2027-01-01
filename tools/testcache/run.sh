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

# --- many files in one call (`--test-each`, what `firn test` uses) --------------------------
mkdir -p "$D/many/tests"
cp "$D/math.fi" "$D/many/tests/shared.fi"
printf '\n#[test]\nfn holds() {}\n' >> "$D/many/tests/shared.fi"
FILES=20
for i in $(seq 10 $((9 + FILES))); do
    printf 'import std.testkit\nimport shared\n\n#[test]\nfn doubles_%s() {\n    testkit.assert_eq_i64(shared.double(%s), %s)\n}\n' \
        "$i" "$i" $((i * 2)) > "$D/many/tests/t$i.fi"
done

# each [flags..]: all test files in one call; sets `out`, `rc`, `skipped`
each() {
    out=$(cd "$D/many" && "$FIRNC" --test-each --format=tap "$@" tests/t*.fi 2>&1)
    rc=$?
    skipped=$(grep -c 'not run again' <<<"$out")
}
expect_each() { # expect_each "label" want_skipped want_rc [flags..]
    local label=$1 want_skipped=$2 want_rc=$3
    shift 3
    each "$@"
    if [ "$skipped/$rc" = "$want_skipped/$want_rc" ]; then ok "$label"; else bad "$label (skipped=$skipped rc=$rc: $(tail -3 <<<"$out"))"; fi
}

expect_each "first call runs every file" 0 0
expect_each "unchanged: none runs again" $FILES 0
sed -i 's/shared.double(10), 20/shared.double(10), 21/' "$D/many/tests/t10.fi"
expect_each "a changed test file runs alone and fails" $((FILES - 1)) 1
sed -i 's/shared.double(10), 21/shared.double(10), 20/' "$D/many/tests/t10.fi"
expect_each "taken back: none runs" $FILES 0
sed -i 's/x \* 2/x * 3/' "$D/many/tests/shared.fi"
expect_each "a changed shared import runs every file" 0 1
sed -i 's/x \* 3/x * 2/' "$D/many/tests/shared.fi"
each
expect_each "--test-all runs every file" 0 0 --test-all
# another report format is another test binary
each --format=json
if [ "$skipped/$rc" = 0/0 ]; then ok "another flag runs every file"; else bad "another flag (skipped=$skipped rc=$rc)"; fi
printf 'fn double(x: i64) -> i64 { return x * 5 }\n#[test]\nfn holds() {}\n' > "$D/many/tests/shared.testing.fi"
expect_each "a new substitute file is seen" 0 1
rm "$D/many/tests/shared.testing.fi"
# another build id stands for another compiler
cp "$FIRNC" "$D/firnc-other"
python3 -I - "$D/firnc-other" <<'PY'
import sys
path = sys.argv[1]
data = bytearray(open(path, "rb").read())
at = data.index(b"\x03\x00\x00\x00GNU\x00") + 8
data[at] ^= 0xFF
open(path, "wb").write(data)
PY
# The speed rule, counted instead of timed so that a loaded server cannot turn it red: unchanged
# files cost no process of their own, and a source they share is read once, however many there are.
count_calls() { # count_calls <shell command>: runs it in the project, traced into $D/trace
    (cd "$D/many" && strace -f -e trace=execve,openat -o "$D/trace" bash -c "exec $1" > /dev/null 2>&1)
}
opens() { grep -c "openat(.*$2\"" "$1"; }
each
count_calls "'$FIRNC' --test-each --format=tap tests/t*.fi"
n=$(grep -c "execve(\"$FIRNC\"" "$D/trace")
if [ "$n" = 1 ]; then ok "unchanged: one process for $FILES files"; else bad "$n processes for $FILES unchanged files"; fi
for source in tests/shared.fi std/testkit.fi; do
    n=$(opens "$D/trace" "$source")
    if [ "$n" = 1 ]; then ok "unchanged: $source is read once"; else bad "$source opened $n times"; fi
done

(cd "$D/many" && "$ROOT/tools/firn/firn" test . > /dev/null 2>&1)
count_calls "'$ROOT/tools/firn/firn' test ."
n=$(grep -c "execve(\"$FIRNC\"" "$D/trace")
if [ "$n" = 1 ]; then ok "firn test starts the compiler once"; else bad "firn test starts the compiler $n times"; fi

# another build id stands for another compiler: it has to build every file itself
cp "$FIRNC" "$D/firnc-other"
python3 -I - "$D/firnc-other" <<'PY'
import sys
path = sys.argv[1]
data = bytearray(open(path, "rb").read())
at = data.index(b"\x03\x00\x00\x00GNU\x00") + 8
data[at] ^= 0xFF
open(path, "wb").write(data)
PY
count_calls "'$D/firnc-other' --test-each --format=tap tests/t*.fi"
n=$(grep -c 'execve("[^"]*/firnc-other"' "$D/trace")
if [ "$n" = $((FILES + 1)) ]; then ok "another compiler builds every file again"; else bad "other compiler: $n starts for $FILES files"; fi

tk_summary testcache

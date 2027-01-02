#!/usr/bin/env bash
# A warm build must never differ from a cold one: each step edits what a module
# takes from another (or a build time input) and compares binary, diagnostics
# and exit code of a cached build with a --no-cache build (docs/CACHE.md).
# Usage: bash tools/cache/run_edits.sh
set -uo pipefail
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
FIRNC=${FIRNC:-$ROOT/compiler/target/release/firnc}
T=$(mktemp -d)
trap 'rm -rf "$T"' EXIT
export FIRNLIB="$ROOT/lib" FIRN_CACHE_DIR="$T/cache"
unset FIRN_NO_CACHE FIRN_CACHE_LOG
mkdir "$T/w"
cp "$ROOT"/tools/cache/edits/*.fi "$T/w/"
cd "$T/w" || exit 1
printf 'first note' > note.txt
FAIL=0
PASS=0
check() { if [ "$2" = "0" ]; then PASS=$((PASS + 1)); else echo "  FAIL  $1"; FAIL=$((FAIL + 1)); fi; }

SRC=main.fi
compare() { # <label>
    rm -f warm cold again
    "$FIRNC" "$SRC" -o warm 2> warm.err
    local w=$?
    "$FIRNC" --no-cache "$SRC" -o cold 2> cold.err
    local c=$?
    "$FIRNC" "$SRC" -o again 2> again.err
    local a=$?
    [ "$w" = "$c" ] && [ "$a" = "$c" ]; check "$1: exit codes" $?
    cmp -s warm.err cold.err && cmp -s again.err cold.err; check "$1: diagnostics" $?
    if [ "$c" = "0" ]; then
        cmp -s warm cold && cmp -s again cold; check "$1: binaries" $?
    fi
    compare_check "$1" "$c"
}

# `check` answers like the build: from scratch, fresh and remembered.
compare_check() { # <label> <build exit code>
    "$FIRNC" check "$SRC" 2> fresh.err
    local f=$?
    "$FIRNC" check "$SRC" 2> kept.err
    local k=$?
    "$FIRNC" check --no-cache "$SRC" 2> scratch.err
    local s=$?
    [ "$f" = "$2" ] && [ "$k" = "$2" ] && [ "$s" = "$2" ]; check "$1: check exit codes" $?
    cmp -s fresh.err cold.err && cmp -s kept.err cold.err && cmp -s scratch.err cold.err
    check "$1: check diagnostics" $?
}

edit() { # <file> <from> <to>
    grep -qF -- "$2" "$1" || { check "edit of $1 applies: $2" 1; return; }
    local text
    text=$(cat "$1")
    printf '%s\n' "${text//"$2"/"$3"}" > "$1"
}

compare "first build"
grep -q '^main.fi\|shapes.fi' cold.err; check "the fixture has a warning" $?
FIRN_CACHE_LOG=1 "$FIRNC" "$SRC" -o hit 2> hit.log
grep -q '^cache: hit' hit.log; check "warnings and include still hit" $?
FIRN_CACHE_LOG=1 "$FIRNC" check main.fi 2> /dev/null
FIRN_CACHE_LOG=1 "$FIRNC" check main.fi 2> hit.log
grep -q '^cache: hit' hit.log; check "a repeated check is remembered" $?
edit shapes.fi "const SIDES: i64 = 4" "const SIDES: i64 = 6"
compare "constant"
edit shapes.fi "return x * 1" "return x * 10"
compare "inline body"
edit shapes.fi "return x + x" "return x + x + x"
compare "generic body"
edit shapes.fi "fn area(w: i64, h: i64) -> i64" "fn area(w: i64, h: i32) -> i64"
edit shapes.fi "return scale(w * h)" "return scale(w * (h as i64))"
compare "signature"
edit shapes.fi "fn area(w: i64, h: i32) -> i64" "fn area(w: i64) -> i64"
edit shapes.fi "return scale(w * (h as i64))" "return scale(w)"
compare "signature the caller does not match"
edit shapes.fi "fn area(w: i64) -> i64" "fn area(w: i64, h: i64) -> i64"
edit shapes.fi "return scale(w)" "return scale(w + h)"
compare "signature restored"
edit main.fi "import std.rt" "import std.rt
import std.strconv"
compare "import added"
edit main.fi "import shapes" "import other as shapes"
sed 's/const SIDES: i64 = 6/const SIDES: i64 = 9/' shapes.fi > other.fi
compare "import changed"
printf 'second note' > note.txt
compare "included file"
rm note.txt
compare "included file missing"

SRC=attrs.fi
compare "carried attribute"
[ ! -s cold.err ]; check "the attribute fixture is clean" $?
edit attrs.fi "return p.a as i32" "return (p.a + 1) as i32"
compare "carried attribute, its function left alone"
edit attrs.fi "fn bump() {" "fn idle() {
}

fn bump() {"
compare "carried attribute goes to a new function"

echo "cache edits: $PASS ok, $FAIL failed"
[ "$FAIL" = "0" ]

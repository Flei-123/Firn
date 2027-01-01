#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0
set -uo pipefail
cd "$(dirname "$0")/../.."
export FIRNLIB=$PWD/lib
FIRNC=${FIRNC:-compiler/target/release/firnc}
DOCS=("$@")
[ $# -gt 0 ] || DOCS=(lib/guide/language.md README.md)
OPT_LEVEL=${LLMDOC_OPT:-release-safe}
RUN_TIMEOUT=20
W=$(mktemp -d "${TMPDIR:-/tmp}/firn-llmdoc.XXXXXX")
trap 'rm -rf "$W"' EXIT
. tools/safety/unsafe/stray.sh
PASS=0
FAIL=0

fail() {
    FAIL=$((FAIL + 1))
    printf '  FAIL %s (%s)\n' "$1" "$2"
    head -6 "$W/log" | sed 's/^/       /'
}

check_build() {
    local source=$1 origin=$2 base=${1%.fi}
    if ! "$FIRNC" --opt-level="$OPT_LEVEL" "$source" -o "$base.bin" > "$W/log" 2>&1; then
        fail "$origin" "does not compile"
        return 1
    fi
    if stray_unsafe "$source" "$W/log"; then
        fail "$origin" "unsafe warning without a raw pointer"
        return 1
    fi
}

check_positive() {
    local source=$1 origin=$2 base=${1%.fi}
    check_build "$source" "$origin" || return 1
    [ -f "$base.build-only" ] && return 0
    local stdin_text=""
    [ -f "$base.stdin" ] && stdin_text=$(sed 's/\\n/\n/g' "$base.stdin")
    local want_exit=0
    [ -f "$base.exit" ] && want_exit=$(head -1 "$base.exit")
    printf '%s' "$stdin_text" | timeout "$RUN_TIMEOUT" "$base.bin" > "$base.out" 2> "$W/log"
    local got_exit=$?
    if [ "$got_exit" -ne "$want_exit" ]; then
        fail "$origin" "exit code $got_exit, expected $want_exit"
        return 1
    fi
    if [ -f "$base.expected" ] && ! diff -q "$base.expected" "$base.out" > /dev/null; then
        diff "$base.expected" "$base.out" > "$W/log"
        fail "$origin" "output differs"
        return 1
    fi
    return 0
}

check_negative() {
    local source=$1 origin=$2 base=${1%.fi}
    if "$FIRNC" --opt-level="$OPT_LEVEL" "$source" -o "$base.bin" > "$W/log" 2>&1; then
        echo "compiled without error" > "$W/log"
        fail "$origin" "expected a compile error"
        return 1
    fi
    [ -f "$base.error" ] || { echo "missing // error: line" > "$W/log"; fail "$origin" "no expected message"; return 1; }
    while IFS= read -r wanted; do
        [ -z "$wanted" ] && continue
        if ! grep -qF -- "$wanted" "$W/log"; then
            fail "$origin" "message '$wanted' not found"
            return 1
        fi
    done < "$base.error"
    return 0
}

# Tests followed by an `output` block must fail and report every line of it.
check_failing_test() {
    local source=$1 origin=$2
    if "$FIRNC" --opt-level="$OPT_LEVEL" --test --format=tap "$source" > "$W/log" 2>&1; then
        fail "$origin" "expected a failing test"
        return 1
    fi
    while IFS= read -r wanted; do
        if ! grep -qF -- "$wanted" "$W/log"; then
            fail "$origin" "report '$wanted' not found"
            return 1
        fi
    done < "${source%.fi}.expected"
}

check_tests() {
    local source=$1 origin=$2
    if [ -f "${source%.fi}.expected" ]; then
        check_failing_test "$source" "$origin"
        return
    fi
    if ! "$FIRNC" --opt-level="$OPT_LEVEL" --test --format=tap "$source" > "$W/log" 2>&1 || grep -q '^not ok' "$W/log"; then
        fail "$origin" "test fails"
        return 1
    fi
    if stray_unsafe "$source" "$W/log"; then
        fail "$origin" "unsafe warning without a raw pointer"
        return 1
    fi
    return 0
}

while IFS=$'\t' read -r mode source origin; do
    case $mode in
    firn) check_positive "$source" "$origin" && { PASS=$((PASS + 1)); printf '  ok   %s\n' "$origin"; } ;;
    firn-build) check_build "$source" "$origin" && { PASS=$((PASS + 1)); printf '  ok   %s (build)\n' "$origin"; } ;;
    firn-test) check_tests "$source" "$origin" && { PASS=$((PASS + 1)); printf '  ok   %s (test)\n' "$origin"; } ;;
    firn-error) check_negative "$source" "$origin" && { PASS=$((PASS + 1)); printf '  ok   %s (error)\n' "$origin"; } ;;
    esac
done < <(for doc in "${DOCS[@]}"; do
    work=$W/$(basename "$doc" .md)
    mkdir -p "$work"
    python3 -I tools/llmdoc/extract.py "$doc" "$work"
done)

echo "llmdoc: $PASS ok, $FAIL errors"
[ "$FAIL" -eq 0 ] && [ "$PASS" -gt 0 ]

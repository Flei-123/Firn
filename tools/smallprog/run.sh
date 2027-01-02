#!/usr/bin/env bash
# Gate of small programs (x86-64 Linux): the size of a fUi window at
# release-small and the separate debug file (--debug-file).
# Environment: FIRNC0, FIRN_WINDOW_LIMIT (octets).
set -euo pipefail
cd "$(dirname "$0")/../.."
export FIRNLIB="$PWD/lib"
FIRNC="${FIRNC0:-$PWD/compiler/target/release/firnc}"
LIMIT="${FIRN_WINDOW_LIMIT:-1500000}"
W=$(mktemp -d)
trap 'rm -rf "$W"' EXIT
FAILED=0

check() { # name, command...
    local name="$1"
    shift
    if "$@"; then
        echo "  OK   $name"
    else
        echo "  FAIL $name"
        FAILED=1
    fi
}

build() { "$FIRNC" --opt-level=release-small "$@" > "$W/build.log" 2>&1 || { cat "$W/build.log"; exit 1; }; }
build_id() { readelf -n "$1" 2>/dev/null | awk '/Build ID/ { print $3 }'; }
trace_of() { "$1" > /dev/null 2> "$W/err" || [ $? -eq 101 ]; sed -n '/^  at /s|(.*/|(|p' "$W/err"; }

build --debug-file examples/fui/hello_window.fi -o "$W/window"
size=$(stat -c %s "$W/window")
echo "fUi window: $size octets, limit $LIMIT"
check "window within the limit" [ "$size" -le "$LIMIT" ]

src=tests/7690_stack_inlined.fi
sed -n 's|^// trace: |  |p' "$src" > "$W/want"
build --debug-file "$src" -o "$W/split"
build "$src" -o "$W/whole"
trace_of "$W/split" > "$W/with"
check "call stack with the debug file" diff "$W/want" "$W/with"
trace_of "$W/whole" > "$W/without_flag"
check "call stack without --debug-file" diff "$W/want" "$W/without_flag"
check "program and debug file share the build ID" \
    [ "$(build_id "$W/split")" = "$(build_id "$W/split.debug")" ]
check "the build ID is there" [ -n "$(build_id "$W/split")" ]
check "the program has no DWARF" bash -c "! readelf -SW '$W/split' | grep -q debug_line"

mv "$W/split.debug" "$W/kept.debug"
check "no stack lines without the file" [ -z "$(trace_of "$W/split")" ]
check "the missing file is named" grep -q "debug file is not there: $W/split.debug" "$W/err"
check "the panic keeps file and line" grep -q '7690_stack_inlined.fi:15' "$W/err"

build --debug-file tests/7691_stack_bounds.fi -o "$W/other"
cp "$W/other.debug" "$W/split.debug"
check "no stack lines with a foreign file" [ -z "$(trace_of "$W/split")" ]
check "the foreign file is reported" grep -q 'belongs to another build' "$W/err"

[ "$FAILED" -eq 0 ] && echo "smallprog: OK" || { echo "smallprog: FAIL"; exit 1; }

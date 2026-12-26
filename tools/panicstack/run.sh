#!/usr/bin/env bash
# Gate of the call stack of a panic: the `// trace:` lines of tests/769*.fi must
# come out, line for line, from both compilers on every target that keeps one.
set -uo pipefail
cd "$(dirname "$0")/../.."
ROOT=$(pwd)
export FIRNLIB="$ROOT/lib" WINEDEBUG=-all

FIRNC="${FIRNC0:-$ROOT/compiler/target/release/firnc}"
TMPD=$(mktemp -d)
trap 'rm -rf "$TMPD"' EXIT
FC1="${FIRNC1:-$TMPD/firnc1}"
[ -x "$FC1" ] || "$FIRNC" bin/firnc1.fi -o "$FC1" || { echo "firnc0 cannot build firnc1"; exit 1; }

FAIL=0
PASS=0

expected() { # the stack of one test, one frame per line
    awk '/^\/\/ trace: /{sub(/^\/\/ trace: /, "  "); print}
         /^\/\/ trace-repeat: /{n=$3; sub(/^\/\/ trace-repeat: [0-9]+ /, "  "); for (k = 0; k < n; k++) print}' "$1"
}

printed() { # stderr of a run -> frames without directories; library lines vary
    grep -E '^  (at|\.\.\.) ' "$1" | sed -E 's#\([^()]*[/\\]#(#; s#^(  at .*\((option|gc)\.fi):[0-9]+\)#\1:*)#'
}

check() { # $1 = name, $2 = source, then the command that runs the program
    local name="$1" src="$2"
    shift 2
    timeout 120 "$@" > /dev/null 2> "$TMPD/err"
    local code=$?
    if [ "$code" = 101 ] && diff <(expected "$src") <(printed "$TMPD/err") > "$TMPD/diff"; then
        PASS=$((PASS + 1))
    else
        FAIL=$((FAIL + 1))
        echo "  FAIL  $name $(basename "$src") (exit $code)"
        head -8 "$TMPD/diff"
    fi
}

for src in tests/769*.fi; do
    for level in dev release-safe; do
        "$FIRNC" --opt-level=$level "$src" -o "$TMPD/a" > "$TMPD/build.log" 2>&1 \
            && check "c0/$level" "$src" "$TMPD/a" || { echo "  FAIL  c0/$level build $src"; FAIL=$((FAIL + 1)); }
    done
    "$FC1" "$src" -o "$TMPD/b" > "$TMPD/build.log" 2>&1 \
        && check c1 "$src" "$TMPD/b" || { echo "  FAIL  c1 build $src"; FAIL=$((FAIL + 1)); }
    if command -v qemu-aarch64 > /dev/null; then
        "$FIRNC" --target=aarch64-linux --opt-level=release-safe "$src" -o "$TMPD/c" > "$TMPD/build.log" 2>&1 \
            && check a64 "$src" qemu-aarch64 "$TMPD/c" || { echo "  FAIL  a64 build $src"; FAIL=$((FAIL + 1)); }
    fi
    if command -v wine > /dev/null; then
        "$FIRNC" --target=x86_64-windows --opt-level=release-safe "$src" -o "$TMPD/d.exe" > "$TMPD/build.log" 2>&1 \
            && check windows "$src" wine "$TMPD/d.exe" || { echo "  FAIL  windows build $src"; FAIL=$((FAIL + 1)); }
    fi
done

# release-fast prints the message of a library panic and no stack.
"$FIRNC" --opt-level=release-fast tests/7692_stack_unwrap.fi -o "$TMPD/f" > "$TMPD/build.log" 2>&1
"$TMPD/f" 2> "$TMPD/err"
if grep -q "unwrap" "$TMPD/err" && ! grep -q "^  at " "$TMPD/err"; then
    PASS=$((PASS + 1))
else
    echo "  FAIL  release-fast still prints a stack or lost the message"
    FAIL=$((FAIL + 1))
fi

echo "panicstack: $PASS ok, $FAIL failed"
[ "$FAIL" = 0 ]

#!/usr/bin/env bash
# Findings of the safety rules (--send-check=on, --borrow=strict) over the whole tree.
# Every program is compiled for TARGET; on top of that one probe per library module checks
# all its functions, also those no program calls. Run it for each target a rule has to hold on:
#   TARGET=x86_64-windows SCOPE=modules bash tools/safety/safety_audit.sh
# ONLY=<regex> limits the library modules by path.
set -u
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
FIRNC=${FIRNC:-$ROOT/compiler/target/release/firnc}
TARGET=${TARGET:-x86_64-linux}
SCOPE=${SCOPE:-all}
STEP=${STEP:-1}
JOBS=${JOBS:-4}
W=$(mktemp -d)
trap 'rm -rf "$W"' EXIT
cd "$ROOT"
modules() {
    find lib -name '*.fi' -printf '%P\n' | sed -E 's,^@[a-z0-9_]+/,,; s,(\.(windows|macos|android|linux))?\.fi$,,' | sort -u | grep -E "${ONLY:-.}"
}
mkdir "$W/mod"
for m in $(modules); do
    printf 'import std.str\nimport %s\nfn main() -> i32 {\n    return 0\n}\n' "${m//\//.}" > "$W/mod/${m//\//_}.fi"
done
ls "$W"/mod/*.fi > "$W/list"
if [ "$SCOPE" = all ]; then
    ls examples/*.fi bench/*.fi tools/*/*.fi bin/*.fi tests/stable/*.fi tests/opt/*.fi tests/diff/*.fi 2>/dev/null
    ls tests/*.fi | awk -v s="$STEP" 'NR % s == 0'
fi >> "$W/list"
export FIRNC W TARGET FIRNLIB="$ROOT/lib"
# fir-raw goes to stdout: 13 GB over the tree, only the messages are kept.
one() {
    n=$(echo "$1" | tr '/' '_')
    FIRN_REACH_CHECKS=0 timeout 120 "$FIRNC" --target="$TARGET" --send-check=on --borrow=strict --emit=fir-raw "$1" 2>&1 > /dev/null | head -c 200000 > "$W/$n.log"
}
export -f one
xargs -P "$JOBS" -I{} bash -c 'one {}' < "$W/list"
RULES="is used after|also passed as 'inout'|points into|into the target of the reference parameter|escapes into|cannot be sent to another thread|changes its receiver|holds a raw pointer|shift count .* is outside|constant overflow"
cat "$W"/*.log | awk '/^error/ {msg=$0} /^ *--> / {sub(/^ *--> /, ""); print msg " @ " $0}' | grep -E "$RULES" | sort -u > "$W/all"
echo "target: $TARGET, scope: $SCOPE"
echo "programs: $(wc -l < "$W/list")"
echo "findings: $(wc -l < "$W/all")"
echo "in lib/: $(grep -c '@ lib/' "$W/all")"
for rule in "was passed as 'inout'" "was freed" "could grow" "was moved" "also passed as 'inout'" "into the target of the reference parameter" "escapes into" "cannot be sent to another thread" "changes its receiver"; do
    echo "$rule: total $(grep -cF "$rule" "$W/all"), lib/ $(grep -F "$rule" "$W/all" | grep -c '@ lib/')"
done
head -${TOP:-25} "$W/all"
# A program that stops at another error was not checked to the end: list it, never count it as clean.
grep -h '^error' -A1 "$W"/*.log | awk '/^error/ {msg=$0} /^ *--> / {sub(/^ *--> /, ""); print msg " @ " $0}' | grep -vE "$RULES" | sort -u > "$W/other"
echo "other errors: $(wc -l < "$W/other"), in lib/: $(grep -c '@ lib/' "$W/other")"
head -${TOP:-25} "$W/other"
if [ -n "${KEEP:-}" ]; then cp "$W/all" "$KEEP"; cp "$W/other" "$KEEP.other"; fi

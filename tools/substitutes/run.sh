#!/usr/bin/env bash
# Gate `substitutes`: replaced clock, random bytes and files in `--test` builds
# (docs/TEST-SUBSTITUTES.md).
# Usage: run.sh   (env: FIRNC, FIRNC1)
set -uo pipefail
cd "$(dirname "$0")/../.."
ROOT=$PWD
export FIRNLIB=$ROOT/lib
FIRNC=${FIRNC:-$ROOT/compiler/target/release/firnc}
D=$(mktemp -d)
trap 'rm -rf "$D"' EXIT
# The sandboxes are created below $TMPDIR: it has to be empty again at the end.
mkdir "$D/tmp"

FC1=${FIRNC1:-$D/firnc1}
if [ ! -x "$FC1" ]; then
    "$FIRNC" bin/firnc1.fi -o "$FC1" || { echo "RED substitutes: firnc1 does not build"; exit 1; }
fi

status=0
red() { echo "RED substitutes: $*"; status=1; }
T=tools/substitutes
# `--test-all` writes its program next to the source: keep it out of the repository.
cp $T/substitutes.fi $T/hidden.fi "$D/"

TMPDIR=$D/tmp "$FIRNC" --test-all "$D/substitutes.fi" > "$D/pass" 2>&1 \
    || { red "substitutes.fi fails"; grep -v '"status":"pass"' "$D/pass" | head -20; }

if TMPDIR=$D/tmp "$FIRNC" --test-all "$D/hidden.fi" > "$D/hidden" 2>&1; then
    red "hidden.fi passes: the sandbox shows real files"
fi
grep -F 'assert failed: expected to fail' "$D/hidden" >/dev/null || red "hidden.fi fails for another reason"
[ -z "$(ls -A "$D/tmp")" ] || red "a sandbox stayed behind: $(ls "$D/tmp" | head -3)"

for cc in "$FIRNC" "$FC1"; do
    name=$(basename "$cc")
    "$cc" $T/plain_build.fi -o "$D/plain" > "$D/out" 2>&1 || { red "$name: plain_build.fi does not build"; continue; }
    "$D/plain" > "$D/out" 2>&1 && red "$name: a substitute outside --test is silently accepted"
    grep -F 'only in a --test build' "$D/out" >/dev/null || red "$name: plain_build.fi says something else"

    "$cc" $T/clauses.fi -o "$D/clauses" > "$D/out" 2>&1 \
        || { red "$name: clauses.fi is refused"; head -10 "$D/out"; continue; }
    [ "$("$D/clauses")" = ok ] || red "$name: clauses.fi does not run"
done

for level in release-safe release-fast; do
    "$FIRNC" --opt-level=$level --emit=asm $T/clauses.fi -o "$D/clauses.s" \
        || { red "$level: clauses.fi does not build"; continue; }
    grep -E '(call|jmp).*(testfake|testbuild)__|^_F0\.(testfake|testbuild)__' "$D/clauses.s" >/dev/null \
        && red "$level: the build still carries the substitute hooks"
done

[ $status -eq 0 ] && echo "GREEN substitutes"
exit $status

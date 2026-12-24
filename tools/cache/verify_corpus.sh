#!/usr/bin/env bash
# FIRN_FNCACHE_VERIFY=1 over every program in tests/: prime the function cache
# with a variant of the program, then build the original with every hit
# recomputed and compare the executable with --no-cache.
#
# Usage: bash tools/cache/verify_corpus.sh [opt levels...]   (long: use bin/heavy)
#   JOBS=n programs at a time (default 4), FIRNC selects the compiler.
set -uo pipefail
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
export FIRNC=${FIRNC:-$ROOT/compiler/target/release/firnc}

# One program: prints a FAIL line, or one word for the summary.
one() {
    local src=$1 level=$2 D
    D=$(mktemp -d)
    cp -r "$TREE/." "$D/"
    cd "$D" || return
    export FIRN_CACHE_DIR="$D/.cache" FIRN_CACHE_LOG=1 FIRNLIB="$ROOT/lib" FIRN_CODEGEN_MIN_FUNCS=1
    cp "$src" "$src.orig"
    printf '\nfn zz_verify_variant(a: u64) -> u64 {\n    return a * 3 + 1\n}\n' >> "$src"
    if ! timeout 300 "$FIRNC" "$level" "$src" -o out > /dev/null 2>&1; then
        echo skipped
    else
        mv "$src.orig" "$src"
        rm -f .cache/objects/*.fc .cache/objects/*.rm .cache/objects/*.o
        if ! FIRN_FNCACHE_VERIFY=1 timeout 600 "$FIRNC" "$level" "$src" -o out 2> log; then
            echo "FAIL $level $src: $(grep -m1 '^error' log)"
        else
            FIRN_CACHE_LOG= timeout 300 "$FIRNC" --no-cache "$level" "$src" -o plain > /dev/null 2>&1
            if ! cmp -s out plain; then
                echo "FAIL $level $src: differs from --no-cache"
            elif grep -q '^cache: fn opt hit=[1-9]' log; then
                echo verified
            else
                echo no-hit
            fi
        fi
    fi
    rm -rf "$D"
}
export -f one
export ROOT

TREE=$(mktemp -d)
export TREE
trap 'rm -rf "$TREE"' EXIT
cp -r "$ROOT/tests" "$TREE/"
levels=("$@")
[ ${#levels[@]} -eq 0 ] && levels=(--opt-level=release-safe)
for level in "${levels[@]}"; do
    (cd "$TREE" && ls tests/*.fi) | xargs -P "${JOBS:-4}" -I{} bash -c 'one "$1" "$2"' _ {} "$level"
done > "$TREE/results"
grep '^FAIL' "$TREE/results"
for word in verified no-hit skipped; do
    echo "$word: $(grep -cx "$word" "$TREE/results")"
done
echo "failed: $(grep -c '^FAIL' "$TREE/results")"
! grep -q '^FAIL' "$TREE/results"

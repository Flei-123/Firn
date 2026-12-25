#!/usr/bin/env bash
# Wall time and peak RSS of a cold build, an unchanged build and builds after a
# one-line change (docs/CACHE.md, "Function cache"), plus the byte comparison of
# the changed build against --no-cache.
#
# Usage: bash tools/cache/measure_fn.sh <tree> <main> <file> <line> <text> [firnc args...]
#   <tree> is copied, <line> of <file> is replaced by <text>; "@N" in <text> is
#   replaced by 2, 3, 4 (one build each). FIRNC selects the compiler.
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
FIRNC=${FIRNC:-$ROOT/compiler/target/release/firnc}
tree=$1 main=$2 file=$3 line=$4 text=$5
shift 5
T=$(mktemp -d)
trap 'rm -rf "$T"' EXIT
mkdir "$T/tree" "$T/cache"
(cd "$tree" && tar -cf - --exclude=.git --exclude=target --exclude='*.img' .) | tar -xf - -C "$T/tree"
cd "$T/tree"
export FIRN_CACHE_DIR="$T/cache" FIRN_CACHE_MAX_MB=4096 FIRNLIB="$T/tree/lib"

build() { # <label> <output> [extra args...]
    local label=$1 out=$2
    shift 2
    /usr/bin/time -f "$label %es %MkB" "$FIRNC" "$@" "$main" -o "$out"
}

build "cold" "$T/a" "$@"
build "unchanged" "$T/a" "$@"
for n in 2 3 4; do
    sed -i "${line}s/.*/${text//@N/$n}/" "$file"
    build "one-line-change" "$T/b" "$@"
done
build "no-cache" "$T/c" --no-cache "$@"
cmp "$T/b" "$T/c" && echo "identical: yes"

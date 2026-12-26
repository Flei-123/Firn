#!/usr/bin/env bash
# Every program of tests/neg says the same through `check` as through a build:
# stderr byte for byte and the exit code, in text and in JSON form.
# Usage: bash tools/check/neg_identity.sh
set -uo pipefail
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
FIRNC=${FIRNC:-$ROOT/compiler/target/release/firnc}
T=$(mktemp -d)
trap 'rm -rf "$T"' EXIT
export FIRNLIB="$ROOT/lib" FIRN_CACHE_DIR="$T/cache"
unset FIRN_NO_CACHE FIRN_CACHE_LOG
cd "$ROOT" || exit 1
FAIL=0
PASS=0

same() { # <file> <flags...>
    local file=$1 b c
    shift
    "$FIRNC" "$@" --no-cache -o "$T/bin" "$file" >"$T/build.err" 2>&1
    b=$?
    "$FIRNC" check "$@" "$file" >"$T/check.err" 2>&1
    c=$?
    if [ "$b" = "$c" ] && cmp -s "$T/build.err" "$T/check.err"; then
        PASS=$((PASS + 1))
    else
        echo "  FAIL  $file $* (build $b, check $c)"
        FAIL=$((FAIL + 1))
    fi
}

for f in tests/neg/*.fi; do
    args=$(sed -n '2s|^// args: ||p' "$f")
    # Unquoted on purpose: one word per flag.
    same "$f" $args
    same "$f" $args --diag=json
done

echo "check neg identity: $PASS ok, $FAIL failed"
[ "$FAIL" = "0" ]

#!/usr/bin/env bash
# tools/binsize/check.sh -- a program carries only what it can reach (compiler/src/prune.rs).
#
# Library code nobody calls must leave no function, no static and no panic
# message behind, on every target, and the whole image stays below a limit.
# Usage: tools/binsize/check.sh        Environment: FIRNC
set -euo pipefail
cd "$(dirname "$0")/../.."
export FIRNLIB="$(pwd)/lib"
FIRNC="${FIRNC:-compiler/target/release/firnc}"
W=$(mktemp -d)
trap 'rm -rf "$W"' EXIT
rc=0

fail() { echo "  FAIL $1"; rc=1; }

check_target() { # $1 = target, $2 = size limit in octets
    local target=$1 limit=$2 size
    "$FIRNC" --no-cache --opt-level=release-safe --target="$target" --keep-asm -o "$W/$target" tools/binsize/main.fi
    size=$(stat -c %s "$W/$target")
    [ "$size" -le "$limit" ] || fail "$target: $size octets, limit $limit"
    for dead in unused_sum UNUSED_TABLE "in 'u32 \* u32'"; do
        ! grep -q -- "$dead" "$W/$target.s" || fail "$target: '$dead' is still in the program"
    done
    grep -q -- "in 'u32 + u32'" "$W/$target.s" || fail "$target: the panic words of live code are missing"
    [ "$(grep -c '\.ascii.*binsize_mod.fi' "$W/$target.s")" -le 1 ] || fail "$target: a source path is stored more than once"
    echo "  $target: $size octets"
}

check_target x86_64-linux 32000
check_target aarch64-linux 24000
check_target x86_64-windows 90000
"$W/x86_64-linux" > "$W/out"
[ "$(cat "$W/out")" = hello ] || fail "wrong output"
exit "$rc"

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

# A closure that stays in its frame links the collector by the source text only:
# nothing reachable uses it, so it must not be set up.
check_idle_collector() { # $1 = target, $2 = program
    "$FIRNC" --no-cache --opt-level=release-safe --target="$1" --emit=asm -o "$W/idle.s" "$2" &&
        "$FIRNC" --no-cache --opt-level=release-safe --target="$1" -o "$W/idle" "$2" || { fail "$1: $2 does not build"; return; }
    ! grep -q gc_init "$W/idle.s" || fail "$1: the idle collector is still set up ($2)"
}

for target in x86_64-linux aarch64-linux x86_64-windows wasm32-browser; do
    check_idle_collector "$target" tests/7044_closure_no_gc.fi
    check_idle_collector "$target" tests/7172_idle_collector_class.fi
done

check_target x86_64-linux 32000
check_target aarch64-linux 24000
check_target x86_64-windows 90000
"$W/x86_64-linux" > "$W/out"
[ "$(cat "$W/out")" = hello ] || fail "wrong output"
exit "$rc"

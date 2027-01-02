#!/usr/bin/env bash
# Size ratchet of the panic stack table (.Lstk_table and .Lstk_ctx) as a share
# of the release-safe compiler, the largest program in the tree.
# Environment: FIRNC0, FIRN_STACK_TABLE_LIMIT (hundredths of a percent).
set -euo pipefail
cd "$(dirname "$0")/../.."
export FIRNLIB="$PWD/lib"
FIRNC="${FIRNC0:-$PWD/compiler/target/release/firnc}"
# Ratchet: only lower it. The target for the whole overhead of the stack
# (table, names, unwinder) is 3 %, which this does not reach yet (r1847).
LIMIT="${FIRN_STACK_TABLE_LIMIT:-520}"
W=$(mktemp -d)
trap 'rm -rf "$W"' EXIT

"$FIRNC" --no-cache --opt-level=release-safe --emit=asm -o "$W/p.s" bin/firnc1.fi
"$FIRNC" --no-cache --opt-level=release-safe -o "$W/p" bin/firnc1.fi
# global symbols around the table, so that the assembler tells its exact size
awk '/^\.Lstk_table:/ { print ".globl stk_begin\nstk_begin:"; inside = 1 }
     inside && /^\.text/ { print ".globl stk_end\nstk_end:"; inside = 0 }
     { print }' "$W/p.s" > "$W/marked.s"
as -o "$W/p.o" "$W/marked.s"
begin=$(nm "$W/p.o" | awk '$3 == "stk_begin" { print $1 }')
end=$(nm "$W/p.o" | awk '$3 == "stk_end" { print $1 }')
[ -n "$begin" ] && [ -n "$end" ] || { echo "stack table size: FAIL, no table found"; exit 1; }
table=$((16#$end - 16#$begin))
size=$(stat -c %s "$W/p")
share=$((table * 10000 / size))
echo "stack table size: $table of $size octets = $share/10000, limit $LIMIT/10000"
[ "$share" -le "$LIMIT" ] || { echo "stack table size: FAIL"; exit 1; }

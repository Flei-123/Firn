#!/usr/bin/env bash
set -u
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
FIRNC=${FIRNC:-$ROOT/compiler/target/release/firnc}
W=$(mktemp -d)
trap 'rm -rf "$W"' EXIT
fail=0
total=0
for f in "$ROOT"/tools/safety/borrow/*.fi; do
    n=$(basename "$f" .fi)
    hdr=$(head -n 1 "$f")
    total=$((total + 1))
    case "$hdr" in
    *expect_error:*)
        want=${hdr#*expect_error: }
        pos=${want%% *}
        text=${want#* }
        out=$("$FIRNC" -o "$W/x" "$f" 2>&1)
        if echo "$out" | grep -qF -- "$text" && echo "$out" | grep -q -- "--> .*:${pos}$"; then :; else
            echo "FAIL $n: expected '$text' at $pos"; echo "$out" | head -4; fail=$((fail + 1))
        fi
        if ! "$FIRNC" --borrow=off --emit=asm -o "$W/x.s" "$f" >/dev/null 2>&1; then
            echo "FAIL $n: must compile with --borrow=off"; fail=$((fail + 1))
        fi
        ;;
    *expect_exit:*)
        want=${hdr#*expect_exit: }
        if ! timeout 60 "$FIRNC" -o "$W/x" "$f" >"$W/log" 2>&1; then
            echo "FAIL $n: does not compile"; head -4 "$W/log"; fail=$((fail + 1)); continue
        fi
        timeout 30 "$W/x" >/dev/null 2>&1
        rc=$?
        if [ "$rc" != "$want" ]; then echo "FAIL $n: exit $rc, want $want"; fail=$((fail + 1)); fi
        rm -f "$W/x"
        ;;
    esac
done
if [ -n "${FIRNC1:-}" ]; then
    export FIRNLIB=$ROOT/lib
    for f in "$ROOT"/tools/safety/borrow/*.fi; do
        n=$(basename "$f" .fi)
        hdr=$(head -n 1 "$f")
        total=$((total + 1))
        case "$hdr" in
        *expect_error:*)
            want=${hdr#*expect_error: }
            pos=${want%% *}
            text=${want#* }
            out=$("$FIRNC1" -o "$W/x1" "$f" 2>&1)
            if echo "$out" | grep -qF -- "$text" && echo "$out" | grep -q -- "--> .*:${pos}$"; then :; else
                echo "FAIL firnc1 $n: expected '$text' at $pos"; echo "$out" | head -4; fail=$((fail + 1))
            fi
            ;;
        *expect_exit:*)
            want=${hdr#*expect_exit: }
            if ! timeout 60 "$FIRNC1" -o "$W/x1" "$f" >"$W/log1" 2>&1; then
                echo "FAIL firnc1 $n: does not compile"; head -4 "$W/log1"; fail=$((fail + 1)); continue
            fi
            timeout 30 "$W/x1" >/dev/null 2>&1
            rc=$?
            if [ "$rc" != "$want" ]; then echo "FAIL firnc1 $n: exit $rc, want $want"; fail=$((fail + 1)); fi
            rm -f "$W/x1"
            ;;
        esac
    done
fi
# No Linux program imports the platform back ends, so their declarations are probed here.
total=$((total + 1))
FIRNC=$FIRNC SCOPE=modules ONLY='^(window|plat|android|appkit)/' bash "$ROOT/tools/safety/safety_audit.sh" > "$W/platform"
if ! grep -qx 'findings: 0' "$W/platform"; then
    echo "FAIL platform modules:"; grep '^error' "$W/platform" | head -8; fail=$((fail + 1))
fi
# Random ownership programs with fixed seeds: whatever is accepted must not touch freed memory.
total=$((total + 1))
if ! python3 -B "$ROOT/tools/safety/borrow_fuzz/run.py" --firnc "$FIRNC" ${FIRNC1:+--firnc1 "$FIRNC1"} \
    --lib "$ROOT/lib" --count 200 --out "$W/fuzz" > "$W/fuzz.log" 2>&1; then
    echo "FAIL borrow_fuzz:"; grep -m8 ': \(crash\|mismatch\|builderror\)' "$W/fuzz.log"; fail=$((fail + 1))
fi
echo "borrow: $((total - fail))/$total"
[ "$fail" = 0 ]

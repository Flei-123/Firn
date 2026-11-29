#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0
set -uo pipefail
cd "$(dirname "$0")/../.."
ROOT=$(pwd)
FIRNC=${FIRNC:-$ROOT/compiler/target/release/firnc}
[ -x "$FIRNC" ] || FIRNC=/root/firn/compiler/target/release/firnc
LIMIT_MS=${LIMIT_MS:-200}
export FIRNLIB="$ROOT/lib"
WORK=$(mktemp -d)
WINE=${WINE:-}
if [ -z "$WINE" ]; then for c in wine64 wine; do command -v "$c" >/dev/null 2>&1 && { WINE=$c; break; }; done; fi
export WINEPREFIX="$WORK/wp" WINEDEBUG=-all WINEARCH=win64
trap 'WINEPREFIX="$WORK/wp" wineserver -k 2>/dev/null; rm -rf "$WORK"' EXIT
rc=0
check() {
    local name=$1 out=$2
    local ms
    ms=$(printf '%s\n' "$out" | tr -d '\r' | awk '/^STW /{print $2}' | tail -1)
    if [ -n "$ms" ] && [ "$ms" -le "$LIMIT_MS" ]; then
        echo "  OK    $name: $(printf '%s' "$out" | tr -d '\r' | grep '^STW' | tail -1) (limit $LIMIT_MS ms)"
    else
        echo "  FAIL  $name: '$(printf '%s' "$out" | tr -d '\r' | tail -2)' (limit $LIMIT_MS ms)"
        rc=1
    fi
}
"$FIRNC" --target=x86_64-linux -o "$WORK/t.lin" tools/windows/waitgc.fi >"$WORK/l.log" 2>&1 || { head -5 "$WORK/l.log"; echo "FAIL linux build"; exit 1; }
check linux "$(timeout 60 xvfb-run -a "$WORK/t.lin" 2>&1)"
if [ -n "$WINE" ] && command -v x86_64-w64-mingw32-as >/dev/null; then
    "$FIRNC" --target=x86_64-windows -o "$WORK/t.exe" tools/windows/waitgc.fi >"$WORK/w.log" 2>&1 || { head -5 "$WORK/w.log"; echo "FAIL windows build"; exit 1; }
    check "windows under wine" "$(timeout 120 xvfb-run -a "$WINE" "$WORK/t.exe" 2>/dev/null)"
else
    echo "  SKIP  windows (no wine or mingw)"
fi
[ $rc -eq 0 ] && echo "RESULT win-waitgc: ok" || echo "RESULT win-waitgc: FAIL"
exit $rc

#!/usr/bin/env bash
# Simulates every operation of lib/hdl with Verilator, then breaks the circuit
# once and expects the bench to notice. Usage: FIRNC=<firnc> bash tools/hdl/run.sh
set -euo pipefail
cd "$(dirname "$0")/../.."
. tools/testkit/firnc.sh
VERILATOR="${VERILATOR:-$(command -v verilator || true)}"
if [ -z "$VERILATOR" ]; then echo "SKIP: verilator is not installed"; exit 0; fi
export FIRNLIB="$PWD/lib"
D="$(mktemp -d)"
trap 'rm -rf "$D"' EXIT

simulate() {
  "$VERILATOR" --cc --exe --build -j 4 --top-module ops_top --Mdir "$D/$1" "$D/$1.v" "$PWD/tools/hdl/ops_bench.cpp" \
    >"$D/$1.log" 2>&1 || { tail -20 "$D/$1.log"; return 2; }
  "$D/$1/Vops_top"
}

"$FIRNC" tools/hdl/ops.fi -o "$D/ops"
"$D/ops" >"$D/good.v"
"$VERILATOR" --lint-only -Wall -Wno-DECLFILENAME -Wno-UNUSED --top-module ops_top "$D/good.v"
simulate good

sed 's/ = a ^ b;/ = a | b;/' "$D/good.v" >"$D/broken.v"
if cmp -s "$D/good.v" "$D/broken.v"; then echo "FAIL: the control changed nothing"; exit 1; fi
code=0
simulate broken >/dev/null || code=$?
if [ "$code" != 1 ]; then echo "FAIL: the control was not noticed (exit $code)"; exit 1; fi
echo "OK: lib/hdl matches the reference, the control was noticed"

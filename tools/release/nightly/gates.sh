#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0
set -uo pipefail
cd "$(dirname "$0")/../../.."
ROOT=$(pwd)
FIRNC=${1:?usage: gates.sh FIRNC LOG-DIR [WIN-FIRNC]}
LOGS=${2:?usage: gates.sh FIRNC LOG-DIR [WIN-FIRNC]}
WIN_FIRNC=${3:-}
mkdir -p "$LOGS"
FAILED=()
run_gate() {
    local name=$1
    shift
    if HEAVY_TIMELIMIT=${GATE_MINUTES:-120} /root/jarvis/bin/heavy "$@" > "$LOGS/$name.log" 2>&1; then
        echo "gate $name green"
    else
        echo "gate $name RED (see $LOGS/$name.log)"
        FAILED+=("$name")
    fi
}
run_gate cargo-test bash -c "cd compiler && cargo test --release"
run_gate fixpoint env FIRNC="$FIRNC" FIXPOINT_STAGES_ONLY=1 bash tools/fixpoint.sh
run_gate smoke bash tools/release/nightly/smoke.sh "$FIRNC"
run_gate toolchain env FIRNC="$FIRNC" WIN_FIRNC="${WIN_FIRNC:-}" bash tools/toolchain/run.sh
run_gate newcomer env FIRNC="$FIRNC" WIN_FIRNC="$WIN_FIRNC" bash tools/release/newcomer.sh ${WIN_FIRNC:+--windows}
printf '%s\n' "${FAILED[@]:-}" | sed '/^$/d' > "$LOGS/failed.txt"
[ ${#FAILED[@]} -eq 0 ]

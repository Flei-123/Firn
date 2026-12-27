#!/usr/bin/env bash
# The merge checks of a worker, in one run. Run it through heavy:
#     /root/jarvis/bin/heavy bash tools/gate/quick.sh
# Exit 0 = nothing is red that known_red.txt does not list.
# Usage: quick.sh [--all] [check ...]   (no check = every check of checks.list)
#        Unchanged checks and test programs are skipped (tools/testskip/README.md); --all runs everything, each program on its own.
# Env:   GATE_PARALLEL (checks at once, 4), GATE_JOBS (test programs at once, 12),
#        GATE_LOGS (keep the logs there), TEST_LEVELS (see tools/testcases/run_one.sh)
set -uo pipefail
cd "$(dirname "$0")/../.."
ROOT=$(pwd)
GATE=tools/gate
if [ "${1:-}" = --all ]; then export TESTSKIP_ALL=1; shift; fi
export FIRNC=$ROOT/compiler/target/release/firnc FIRNLIB=$ROOT/lib
export GATE_JOBS=${GATE_JOBS:-12} TEST_LEVELS=${TEST_LEVELS:-"devfast opt"}
unset CARGO_TARGET_DIR   # most tools expect the compiler below compiler/target

if [ -z "${GATE_LOGS:-}" ]; then
    GATE_LOGS=$(mktemp -d)
    trap 'rm -rf "$GATE_LOGS"' EXIT
fi
mkdir -p "$GATE_LOGS"
rm -f "$GATE_LOGS"/*.red "$GATE_LOGS"/*.log
started=$SECONDS

if ! cargo build --release --manifest-path compiler/Cargo.toml > "$GATE_LOGS/build.log" 2>&1; then
    tail -30 "$GATE_LOGS/build.log"
    echo "GATE FAIL: the compiler does not build"
    exit 1
fi

export TESTSKIP_STATS=$GATE_LOGS/testskip.stats
: > "$TESTSKIP_STATS"
. tools/testskip/skip.sh
export TESTSKIP_COMMIT=$(ts_commit)

ran=()
if [ "$#" -gt 0 ]; then
    ran=("$@")
else
    mapfile -t ran < <(grep -v '^#' "$GATE/checks.list" | awk 'NF { print $1 }')
fi
printf '%s\n' "${ran[@]}" | GATE_LOGS=$GATE_LOGS xargs -P "${GATE_PARALLEL:-4}" -I{} bash "$GATE/run_check.sh" {}

bash "$GATE/verdict.sh" "$GATE_LOGS" "${ran[@]}"
rc=$?
ts_summary
ts_prune
echo "gate time: $((SECONDS - started)) s"
exit "$rc"

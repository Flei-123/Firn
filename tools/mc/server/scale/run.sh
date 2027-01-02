#!/usr/bin/env bash
# tools/mc/server/scale/run.sh -- CPU time per entity tick with 1000 / 5000 mobs (SCALE_BIG=1 adds 30000), twice each: the state
# hash must repeat. SCALE_WORLDGEN=<data dir> uses real terrain. Limits are per tick in ms, generous because CPU time grows on a
# loaded machine; they are there to catch a return of quadratic searches. SCALE_LIMIT_MS_<mobs>=<ms> overrides one.
set -uo pipefail
cd "$(dirname "$0")/../../../.."
. tools/testkit/firnc.sh
export FIRNLIB="$PWD/lib"
W=$(mktemp -d)
trap 'rm -rf "$W"' EXIT
ERR=0
TERRAIN=()
[ -n "${SCALE_WORLDGEN:-}" ] && TERRAIN=(--worldgen "$SCALE_WORLDGEN")

fail() { echo "  FAIL  $1"; ERR=1; }
pass() { echo "  ok    $1"; }

"$FIRNC" --opt-level=release-fast -o "$W/bench" tools/mc/server/scale/mob_bench.fi 2>"$W/err" || { fail "compile mob_bench"; head -5 "$W/err"; exit 1; }

# measure <mobs> <ticks> <warmup> <limit ms>
measure() {
    local first second override="SCALE_LIMIT_MS_$1"
    local limit=${!override:-$4}
    first=$("$W/bench" --mobs "$1" --ticks "$2" --warmup "$3" "${TERRAIN[@]}") || { fail "run $1"; return; }
    second=$("$W/bench" --mobs "$1" --ticks "$2" --warmup "$3" "${TERRAIN[@]}") || { fail "run $1"; return; }
    echo "        $first"
    case "$first" in "mobs=$1 "*) ;; *) fail "placed $1"; return ;; esac
    [ "${first##*hash=}" = "${second##*hash=}" ] && pass "hash $1 repeats" || fail "hash $1 differs: ${second##*hash=}"
    local us=${first#*cpu_us=}
    us=${us%% *}
    [ "$us" -le $((limit * 1000)) ] && pass "tick $1: $us us (limit $limit ms)" || fail "tick $1: $us us (limit $limit ms)"
}

measure 1000 60 20 60
measure 5000 30 20 300
[ "${SCALE_BIG:-0}" = 1 ] && measure 30000 5 3 4000
exit $ERR

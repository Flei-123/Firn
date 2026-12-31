#!/usr/bin/env bash
# tools/mc/server/perf_multi_bot.sh -- four players far apart, each with its own mobs, on one firnmc-server: every bot spawns its mobs
# and stays connected, the server keeps running without a panic; CPU ms per tick is printed, not judged.
# Env: FIRNC, PERF_SRV (ready release-safe mcsrv), PERF_MOBS_EACH. ~1 min.
set -uo pipefail
cd "$(dirname "$0")/../../.."
. tools/mc/server/perf_env.sh

MOBS_EACH=${PERF_MOBS_EACH:-50}
SPOTS=("0 0" "600 0" "0 600" "600 600")
WINDOW_S=20

W=$(mktemp -d)
FPID=""; BOTS=""
cleanup() {
    for p in $BOTS $FPID; do kill "$p" 2>/dev/null; done
    sleep 1
    for p in $BOTS $FPID; do kill -9 "$p" 2>/dev/null; done
    rm -rf "$W"
}
trap cleanup EXIT

build_server "$W/mcsrv"
PORT=$(free_port)
start_firn "$W/mcsrv" "$PORT" "$W/firn.out"
export MOB_PERF_NO_SPAWN=1
export MOB_PERF_SETUP="$WEATHER_SETUP"
for i in "${!SPOTS[@]}"; do
    MOB_PERF_NAME="PerfBot$i" MOB_PERF_AT="${SPOTS[$i]}" node tools/mc/server/bot_mob_perf.cjs 127.0.0.1 "$PORT" "$MOBS_EACH" \
        $((WINDOW_S + 15)) </dev/null >"$W/bot$i" &
    BOTS="$BOTS $!"
done
for i in "${!SPOTS[@]}"; do
    wait_line "$W/bot$i" spawned= 90 || { fail "bot $i did not spawn"; cat "$W/bot$i"; }
done
before=$(cpu_ms "$FPID")
sleep "$WINDOW_S"
after=$(cpu_ms "$FPID")
awk -v d="$after" -v s="$before" -v t=$((WINDOW_S * 20)) 'BEGIN { printf "  CPU ms per tick with 4 players: %.3f\n", (d - s) / t }'
for i in "${!SPOTS[@]}"; do
    wait_line "$W/bot$i" '^done mobs=' 60 || fail "bot $i did not finish"
    alive=$(sed -n 's/^done mobs=\([0-9]*\).*/\1/p' "$W/bot$i")
    # Far apart, so a player only sees its own mobs.
    if [ "${alive:-0}" -ge "$MOBS_EACH" ]; then pass "bot $i sees $alive mobs"; else fail "bot $i: $(tr '\n' ' ' <"$W/bot$i")"; fi
done
if kill -0 "$FPID" 2>/dev/null; then pass "server still running"; else fail "server died"; fi
if grep -qiE 'panic|abort|out of bounds' "$W/firn.out"; then fail "server log:"; grep -iE -m5 'panic|abort|out of bounds' "$W/firn.out"; else pass "no panic in the server log"; fi
exit $ERR

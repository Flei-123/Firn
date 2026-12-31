#!/usr/bin/env bash
# tools/mc/server/perf_vs_vanilla.sh -- server CPU time per tick against vanilla 1.20.1, same bot on both at the same time
#   (so both see the same machine load), flat world, view 8. Limits: idle with one player, and CPU per mob relative to
#   vanilla. PERF_SRV=<mcsrv> skips the build; PERF_IDLE_MS, PERF_MOB_RATIO, PERF_MOBS override the limits.
set -uo pipefail
cd "$(dirname "$0")/../../.."
REPO=$(pwd)
. tools/testkit/firnc.sh
export FIRNLIB="$REPO/lib"
JARS=${MC_JARS:-/root/.w5/jars}
IDLE_LIMIT_MS=${PERF_IDLE_MS:-1.0}
MOB_RATIO_LIMIT=${PERF_MOB_RATIO:-0.25}
MOBS=${PERF_MOBS:-200}
# Both servers settle before the window. Vanilla compiles its hot code while it runs: a short settle time measures the
# compiler and flatters us by a factor of three per mob.
SETTLE_S=${PERF_SETTLE_S:-60}
WINDOW_S=30
WINDOW_TICKS=$((WINDOW_S * 20))
# The bot places one egg every 60 ms.
SPAWN_S=$(((MOBS * 62 + 999) / 1000))
ERR=0

fail() { echo "  FAIL  $1"; ERR=1; }
pass() { echo "  ok    $1"; }

# check <name> <value> <limit>
check() {
    if awk -v v="$2" -v l="$3" 'BEGIN { exit !(v <= l) }'; then pass "$1: $2 (limit $3)"; else fail "$1: $2 (limit $3)"; fi
}

# A walk over the whole entity table costs the same for 1 entity as for 2000: every walk goes through table_next/prev.
check_entity_walks() {
    local found
    found=$(grep -rn -B1 'while i < ent_table\.TABLE_CAP' lib/mc/server | grep -E 'i(: usize)? = [^=]' | grep -vE 'ent_table\.table_(next|prev)\(')
    if [ -z "$found" ]; then pass "entity walks skip free slots"; else fail "entity walk over every slot:"; echo "$found"; fi
}

W=$(mktemp -d)
VPID=""; FPID=""
cleanup() {
    exec 3>&- 2>/dev/null
    for p in $VPID $FPID; do kill "$p" 2>/dev/null; done
    sleep 1
    for p in $VPID $FPID; do kill -9 "$p" 2>/dev/null; done
    rm -rf "$W"
}
trap cleanup EXIT
free_port() { python3 -I -c 'import socket;s=socket.socket();s.bind(("127.0.0.1",0));print(s.getsockname()[1])'; }
cpu_ms() { awk -v hz="$(getconf CLK_TCK)" '{ print ($14 + $15) * 1000 / hz }' "/proc/$1/stat"; }

check_entity_walks

if [ -n "${PERF_SRV:-}" ]; then
    cp "$PERF_SRV" "$W/mcsrv"
else
    "$FIRNC" --opt-level=release-safe -o "$W/mcsrv" demos/mcsrv/main.fi 2>"$W/err" || { fail "compile mcsrv"; head -5 "$W/err"; exit 1; }
fi
VPORT=$(free_port); FPORT=$(free_port)
mkdir -p "$W/vanilla"
printf '%s\n' online-mode=false "server-port=$VPORT" 'level-type=minecraft\:flat' view-distance=8 simulation-distance=8 \
    spawn-protection=0 enforce-secure-profile=false generate-structures=false gamemode=creative force-gamemode=true \
    >"$W/vanilla/server.properties"
echo "eula=true" >"$W/vanilla/eula.txt"
mkfifo "$W/vanilla/in"; exec 3<>"$W/vanilla/in"
(cd "$W/vanilla" && exec java -Xmx2G -jar "$JARS/server-1.20.1.jar" --nogui <in >server.out 2>&1) &
VPID=$!
for _ in $(seq 1 600); do grep -q 'Done (' "$W/vanilla/server.out" 2>/dev/null && break; sleep 0.2; done
grep -q 'Done (' "$W/vanilla/server.out" || { fail "vanilla server did not start"; exit 1; }
printf 'gamerule doMobSpawning false\ntime set noon\ngamerule doDaylightCycle false\nkill @e[type=!player]\n' >&3
"$W/mcsrv" --port "$FPORT" --spawning 2 --mode 1 >"$W/firn.out" 2>&1 &
FPID=$!
for _ in $(seq 1 250); do grep -q listening "$W/firn.out" && break; sleep 0.02; done
grep -q listening "$W/firn.out" || { fail "mcsrv did not start"; exit 1; }

# measure <mobs> <seconds until the window opens>: sets V_MS and F_MS, CPU ms per tick of each server.
measure() {
    local mobs=$1 wait_s=$2 stay v0 f0 v1 f1 a b
    stay=$((wait_s + WINDOW_S))
    node tools/mc/server/bot_mob_perf.cjs 127.0.0.1 "$VPORT" "$mobs" "$stay" >"$W/bot.vanilla" & a=$!
    node tools/mc/server/bot_mob_perf.cjs 127.0.0.1 "$FPORT" "$mobs" "$stay" >"$W/bot.firn" & b=$!
    sleep "$wait_s"
    v0=$(cpu_ms "$VPID"); f0=$(cpu_ms "$FPID")
    sleep "$WINDOW_S"
    v1=$(cpu_ms "$VPID"); f1=$(cpu_ms "$FPID")
    wait "$a" "$b"
    grep -q spawned= "$W/bot.vanilla" && grep -q spawned= "$W/bot.firn" || { fail "a bot did not finish"; exit 1; }
    V_MS=$(awk -v d="$v1" -v s="$v0" -v t="$WINDOW_TICKS" 'BEGIN { printf "%.3f", (d - s) / t }')
    F_MS=$(awk -v d="$f1" -v s="$f0" -v t="$WINDOW_TICKS" 'BEGIN { printf "%.3f", (d - s) / t }')
    echo "  mobs $mobs: CPU ms per tick vanilla $V_MS, firn $F_MS ($(cat "$W/bot.vanilla") / $(cat "$W/bot.firn"))"
}

per_mob_us() { awk -v full="$1" -v idle="$2" -v n="$MOBS" 'BEGIN { printf "%.2f", (full - idle) * 1000 / n }'; }

measure 0 "$SETTLE_S"
V_IDLE=$V_MS; F_IDLE=$F_MS
measure "$MOBS" $((SPAWN_S + SETTLE_S))
V_MOB=$(per_mob_us "$V_MS" "$V_IDLE"); F_MOB=$(per_mob_us "$F_MS" "$F_IDLE")
RATIO=$(awk -v f="$F_MOB" -v v="$V_MOB" 'BEGIN { printf "%.2f", (v > 0) ? f / v : 99 }')
echo "  per mob: vanilla $V_MOB us, firn $F_MOB us"
check "idle CPU ms per tick" "$F_IDLE" "$IDLE_LIMIT_MS"
check "CPU per mob, firn / vanilla" "$RATIO" "$MOB_RATIO_LIMIT"

# Negative control: the same check has to reject a server that costs twice the limit.
if (ERR=0; check control "$(awk -v l="$IDLE_LIMIT_MS" 'BEGIN { print l * 2 }')" "$IDLE_LIMIT_MS" >/dev/null; [ "$ERR" = 1 ]); then
    pass "negative control rejects a value over the limit"
else
    fail "negative control accepted a value over the limit"
fi
exit $ERR

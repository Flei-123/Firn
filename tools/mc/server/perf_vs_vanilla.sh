#!/usr/bin/env bash
# tools/mc/server/perf_vs_vanilla.sh -- server CPU time per tick against vanilla 1.20.1, same bot on both at the same time:
# idle CPU ms per tick of firnmc-server by day and by night (limit 1 ms) and CPU per mob (limit a quarter of vanilla's). Negative control: a limit that
# must be missed. Vanilla counts its tick and network threads (see vanilla_cpu_ms), firn its whole process.
# WHY four servers at once (idle and mobs, for both): per mob is the difference of two readings, and CPU time swings by a factor
# of two with the load of the machine. Only readings of the same window may be subtracted. Vanilla compiles its hot code for
# minutes, hence the warm-up; the median over the windows drops spikes.
# Env: MC_JARS, FIRNC, PERF_SRV (ready release-safe mcsrv), PERF_IDLE_MS, PERF_MOB_RATIO, PERF_MOBS, PERF_WARM_S, PERF_WINDOWS. ~6 min.
set -uo pipefail
cd "$(dirname "$0")/../../.."
. tools/mc/server/perf_env.sh

JARS=${MC_JARS:-/root/.w5/jars}
IDLE_LIMIT_MS=${PERF_IDLE_MS:-1.0}
MOB_RATIO_LIMIT=${PERF_MOB_RATIO:-0.25}
MOBS=${PERF_MOBS:-200}
WARM_S=${PERF_WARM_S:-150}
WINDOWS=${PERF_WINDOWS:-9}
WINDOW_S=20
WINDOW_TICKS=$((WINDOW_S * 20))
# Longer than the whole run; the trap ends the bots.
BOT_STAY_S=900
ROLES="idle mobs"

# A walk over the whole entity table costs the same for 1 entity as for 2000: every walk goes through table_next/prev.
check_entity_walks() {
    local found
    found=$(grep -rn -B1 'while i < ent_table\.TABLE_CAP' lib/mc/server | grep -E 'i(: usize)? = [^=]' | grep -vE 'ent_table\.table_(next|prev)\(')
    if [ -z "$found" ]; then pass "entity walks skip free slots"; else fail "entity walk over every slot:"; echo "$found"; fi
}

W=$(mktemp -d)
PIDS=""
cleanup() {
    for p in $PIDS; do kill "$p" 2>/dev/null; done
    sleep 1
    for p in $PIDS; do kill -9 "$p" 2>/dev/null; done
    rm -rf "$W"
}
trap cleanup EXIT

# start_vanilla <dir> <port>: sets VPID once the world is open.
start_vanilla() {
    mkdir -p "$1"
    printf '%s\n' online-mode=false "server-port=$2" 'level-type=minecraft\:flat' view-distance=8 simulation-distance=8 \
        spawn-protection=0 enforce-secure-profile=false generate-structures=false gamemode=creative force-gamemode=true \
        >"$1/server.properties"
    echo "eula=true" >"$1/eula.txt"
    op_offline "$1" PerfBot
    (cd "$1" && exec java -Xmx2G -jar "$JARS/server-1.20.1.jar" --nogui </dev/null >server.out 2>&1) &
    VPID=$!
    PIDS="$PIDS $VPID"
    wait_line "$1/server.out" 'Done (' 180 || { fail "vanilla server did not start"; exit 1; }
}

# start_bot <port> <mobs> <out>
start_bot() {
    mkfifo "$3.in"
    node tools/mc/server/bot_mob_perf.cjs 127.0.0.1 "$1" "$2" "$BOT_STAY_S" <>"$3.in" >"$3" &
    PIDS="$PIDS $!"
}

check_entity_walks
build_server "$W/mcsrv"
# No other mobs than the eggs, and no cramming damage: firnmc-server has none, so vanilla would lose part of its crowd.
export MOB_PERF_NO_SPAWN=1
export MOB_PERF_SETUP="$WEATHER_SETUP;/gamerule maxEntityCramming 0;/kill @e[type=!player]"
declare -A PID
for role in $ROLES; do
    count=0
    [ "$role" = mobs ] && count=$MOBS
    port=$(free_port)
    start_vanilla "$W/vanilla-$role" "$port"
    PID[vanilla-$role]=$VPID
    start_bot "$port" "$count" "$W/bot.vanilla-$role"
    port=$(free_port)
    start_firn "$W/mcsrv" "$port" "$W/firn-$role.out"
    PID[firn-$role]=$FPID
    PIDS="$PIDS $FPID"
    start_bot "$port" "$count" "$W/bot.firn-$role"
done
for side in vanilla firn; do
    for role in $ROLES; do
        wait_line "$W/bot.$side-$role" spawned= 120 || { fail "bot on $side-$role did not spawn"; cat "$W/bot.$side-$role"; exit 1; }
    done
done
# A command the server does not know or allow is answered with a suggestion to edit it: then the two worlds differ.
for side in vanilla firn; do
    for role in $ROLES; do
        grep -q suggest_command "$W/bot.$side-$role" && { fail "a setup command was refused on $side-$role"; exit 1; }
    done
done
# After the joins, so that the network threads exist.
for role in $ROLES; do calm_vanilla "${PID[vanilla-$role]}"; done
sleep "$WARM_S"

read_cpu() { case $1 in vanilla-*) vanilla_cpu_ms "${PID[$1]}" ;; *) cpu_ms "${PID[$1]}" ;; esac; }

median() { sort -g "$1" | awk '{ a[NR] = $1 } END { print (NR % 2) ? a[(NR + 1) / 2] : (a[NR / 2] + a[NR / 2 + 1]) / 2 }'; }

declare -A BEFORE
for _ in $(seq 1 "$WINDOWS"); do
    for s in "${!PID[@]}"; do BEFORE[$s]=$(read_cpu "$s"); done
    sleep "$WINDOW_S"
    for s in "${!PID[@]}"; do
        awk -v d="$(read_cpu "$s")" -v b="${BEFORE[$s]}" -v t="$WINDOW_TICKS" 'BEGIN { printf "%.3f\n", (d - b) / t }' >>"$W/ms.$s"
    done
    for side in vanilla firn; do
        awk -v full="$(tail -1 "$W/ms.$side-mobs")" -v idle="$(tail -1 "$W/ms.$side-idle")" -v n="$MOBS" \
            'BEGIN { printf "%.2f\n", (full - idle) * 1000 / n }' >>"$W/us.$side"
    done
done
for s in vanilla-idle vanilla-mobs firn-idle firn-mobs; do echo "  $s ms/tick: $(tr '\n' ' ' <"$W/ms.$s")"; done
for side in vanilla firn; do echo "  $side us/mob by window: $(tr '\n' ' ' <"$W/us.$side")"; done
for side in vanilla firn; do
    kill -0 "${PID[$side-mobs]}" 2>/dev/null || fail "$side died during the measurement"
done

# At night the growth rules also ask for the light of lamps, at every grass block they pick.
echo '/time set midnight' >"$W/bot.firn-idle.in"
sleep 2
for _ in 1 2 3; do
    before=$(cpu_ms "${PID[firn-idle]}")
    sleep "$WINDOW_S"
    awk -v d="$(cpu_ms "${PID[firn-idle]}")" -v b="$before" -v t="$WINDOW_TICKS" 'BEGIN { printf "%.3f\n", (d - b) / t }' >>"$W/ms.firn-night"
done

# Both crowds have to be about as large, or the two servers did different work. (Some zombies die on both.)
declare -A ALIVE
for side in vanilla firn; do
    echo census >"$W/bot.$side-mobs.in"
    wait_line "$W/bot.$side-mobs" '^census=' 30
    ALIVE[$side]=$(sed -n 's/^census=//p' "$W/bot.$side-mobs")
    echo "  $side mobs alive at the end: ${ALIVE[$side]:-?} of $MOBS"
done
DIFF=$((${ALIVE[vanilla]:-0} - ${ALIVE[firn]:-0}))
[ "${DIFF#-}" -le $((MOBS / 10)) ] || fail "the two crowds differ by ${DIFF#-} mobs"

V_MOB=$(median "$W/us.vanilla"); F_MOB=$(median "$W/us.firn")
RATIO=$(awk -v f="$F_MOB" -v v="$V_MOB" 'BEGIN { printf "%.2f", (v > 0) ? f / v : 99 }')
echo "  per mob (median): vanilla $V_MOB us, firn $F_MOB us"
awk -v v="$V_MOB" 'BEGIN { exit !(v <= 0) }' && fail "vanilla per mob is not positive: the measurement is void, not the server"
check "idle CPU ms per tick" "$(median "$W/ms.firn-idle")" "$IDLE_LIMIT_MS"
check "idle CPU ms per tick at night" "$(median "$W/ms.firn-night")" "$IDLE_LIMIT_MS"
check "CPU per mob, firn / vanilla" "$RATIO" "$MOB_RATIO_LIMIT"

# Negative control: the same check has to reject a server that costs twice the limit.
if (ERR=0; check control "$(awk -v l="$IDLE_LIMIT_MS" 'BEGIN { print l * 2 }')" "$IDLE_LIMIT_MS" >/dev/null; [ "$ERR" = 1 ]); then
    pass "negative control rejects a value over the limit"
else
    fail "negative control accepted a value over the limit"
fi
exit $ERR

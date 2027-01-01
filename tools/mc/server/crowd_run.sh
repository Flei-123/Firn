#!/usr/bin/env bash
# tools/mc/server/crowd_run.sh -- many walking players at once: everybody gets in and stays, the server holds 20 ticks per
# second and a tick costs at most CROWD_CPU_LIMIT_MS of CPU (a client that stops reading: tests/8082). The CPU limit is the
# verdict that a loaded machine does not sway: it goes red when packets are encoded per viewer again.
# Env: FIRNC, PERF_SRV (ready release-safe mcsrv), CROWD_N (200), CROWD_VIEW (5), CROWD_CPU_LIMIT_MS (25), CROWD_VANILLA=1, CROWD_PROFILE=<ticks> (print
# the server's CPU time per tick phase), MC_JARS, JAVA.
set -uo pipefail
cd "$(dirname "$0")/../../.."
. tools/mc/server/perf_env.sh

N=${CROWD_N:-200}
VIEW=${CROWD_VIEW:-5}
PER_PROCESS=50
WINDOW_S=40
MIN_TPS=19.5
# Half a tick of one core; per-viewer encoding needed more than 90 ms for 200 players.
CPU_LIMIT_MS=${CROWD_CPU_LIMIT_MS:-25}
JARS=${MC_JARS:-/root/.w5/jars}
JAVA=${JAVA:-/root/tools/jdk25/bin/java}

W=$(mktemp -d)
SPID=""; BOTS=""
stop_all() {
    exec 3>&- 2>/dev/null
    for p in $BOTS $SPID; do kill "$p" 2>/dev/null; done
    sleep 2
    for p in $BOTS $SPID; do kill -9 "$p" 2>/dev/null; done
    BOTS=""; SPID=""
}
trap 'stop_all; rm -rf "$W"' EXIT

rss_mb() { awk '/VmRSS/ { print int($2 / 1024) }' "/proc/$1/status"; }

# crowd <label> <port> <server pid> <cpu function>
crowd() {
    local label=$1 port=$2 pid=$3 cpu=$4 first=0 join_s before after per_tick
    join_s=$((N * 150 / 1000 + 15))
    while [ "$first" -lt "$N" ]; do
        node tools/mc/server/crowd_bot.cjs 127.0.0.1 "$port" "$first" $((N - first < PER_PROCESS ? N - first : PER_PROCESS)) \
            $((join_s + WINDOW_S + 45)) >"$W/$label.bots$first" 2>&1 &
        BOTS="$BOTS $!"
        first=$((first + PER_PROCESS))
        sleep 8
    done
    sleep "$join_s"
    before=$($cpu "$pid")
    sleep "$WINDOW_S"
    after=$($cpu "$pid")
    local live=0 lost=0 tps=99 f line
    for f in "$W/$label".bots*; do
        line=$(tail -n 1 "$f")
        live=$((live + $(echo "$line" | sed -n 's/.*"live":\([0-9]*\).*/\1/p;t;s/.*/0/p')))
        lost=$((lost + $(echo "$line" | sed -n 's/.*"lost":\([0-9]*\).*/\1/p;t;s/.*/0/p')))
        tps=$(echo "$line" | sed -n 's/.*"tps":\([0-9.]*\).*/\1/p' | awk -v m="$tps" '{ print ($1 < m) ? $1 : m }')
    done
    # CPU over the ticks that really ran: a slow server runs fewer than 20 a second.
    per_tick=$(awk -v a="$after" -v b="$before" -v r="$tps" -v w="$WINDOW_S" 'BEGIN { if (r > 0 && r < 99) printf "%.2f", (a - b) / (r * w); else print "unmeasured" }')
    echo "  $label: players=$live lost=$lost tps=${tps} rss_mb=$(rss_mb "$pid") cpu_ms_per_tick=$per_tick cpu_cores=$(awk -v a="$after" -v b="$before" -v w="$WINDOW_S" 'BEGIN { printf "%.2f", (a - b) / (w * 1000) }') load=$(cut -d' ' -f1 /proc/loadavg)"
    # Vanilla is the comparison, not the subject: its numbers are printed and judge nothing.
    [ "$label" = firn ] || return 0
    if [ "$live" -eq "$N" ] && [ "$lost" -eq 0 ]; then pass "$label: all $N players in"; else fail "$label: $live of $N players, $lost lost"; fi
    if awk -v v="$tps" -v l="$MIN_TPS" 'BEGIN { exit !(v >= l && v < 99) }'; then pass "$label: tick rate $tps"; else fail "$label: tick rate $tps below $MIN_TPS"; fi
    if [ "$per_tick" = unmeasured ]; then fail "$label: CPU ms per tick unmeasured"; else check "$label: CPU ms per tick" "$per_tick" "$CPU_LIMIT_MS"; fi
    [ "$lost" -eq 0 ] || grep -ho '"reasons":{.*}' "$W/$label".bots* | sort | uniq -c | tail -n 4
}

build_server "$W/mcsrv"
PORT=$(free_port)
"$W/mcsrv" --port "$PORT" --mode 1 --view "$VIEW" --max-players $((N + 5)) --profile "${CROWD_PROFILE:-0}" >"$W/firn.out" 2>&1 &
SPID=$!
wait_line "$W/firn.out" listening 30 || { fail "firn did not start"; exit 1; }
crowd firn "$PORT" "$SPID" cpu_ms
[ -z "${CROWD_PROFILE:-}" ] || grep -v joined "$W/firn.out" | tail -n 30
if kill -0 "$SPID" 2>/dev/null; then pass "server still running"; else fail "server died"; fi
stop_all

if [ "${CROWD_VANILLA:-0}" = 1 ]; then
    PORT=$(free_port)
    mkdir -p "$W/vanilla"
    printf 'eula=true\n' >"$W/vanilla/eula.txt"
    printf '%s\n' online-mode=false "server-port=$PORT" level-type=flat generate-structures=false "max-players=$((N + 5))" "view-distance=$VIEW" \
        "simulation-distance=$VIEW" gamemode=creative spawn-monsters=false spawn-animals=false spawn-protection=0 max-tick-time=-1 >"$W/vanilla/server.properties"
    mkfifo "$W/console"
    (cd "$W/vanilla" && exec "$JAVA" -Xmx4G -jar "$JARS/server-1.20.1.jar" nogui <"$W/console" >"$W/vanilla.out" 2>&1) &
    SPID=$!
    exec 3>"$W/console"
    wait_line "$W/vanilla.out" 'Done (' 600 || { fail "vanilla did not start"; exit 1; }
    calm_vanilla "$SPID"
    crowd vanilla "$PORT" "$SPID" vanilla_cpu_ms
    kill -0 "$SPID" 2>/dev/null || { fail "vanilla died"; tail -n 15 "$W/vanilla.out" | cut -c1-200; }
fi
exit $ERR

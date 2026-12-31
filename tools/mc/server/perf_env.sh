# shellcheck shell=bash
# tools/mc/server/perf_env.sh -- what the CPU measurements share (source it from the repo root): one firnmc-server binary, ports,
# process CPU time and the verdict line.
. tools/testkit/firnc.sh
export FIRNLIB="$PWD/lib"
ERR=0
# Rain keeps the zombies from burning away. Not night: there the random ticks search for lamps around every grass block, a cost
# of its own that swamps the idle reading.
WEATHER_SETUP='/gamerule doDaylightCycle false;/gamerule doWeatherCycle false;/weather rain'

fail() { echo "  FAIL  $1"; ERR=1; }
pass() { echo "  ok    $1"; }

# check <name> <value> <limit>
check() {
    if awk -v v="$2" -v l="$3" 'BEGIN { exit !(v <= l) }'; then pass "$1: $2 (limit $3)"; else fail "$1: $2 (limit $3)"; fi
}

free_port() { python3 -I -c 'import socket;s=socket.socket();s.bind(("127.0.0.1",0));print(s.getsockname()[1])'; }

cpu_ms() { awk -v hz="$(getconf CLK_TCK)" '{ print ($14 + $15) * 1000 / hz }' "/proc/$1/stat"; }

# Vanilla waits for the next tick by parking 100 us at a time; those wakeups cost about as much CPU as the work itself, so
# its CPU time barely moved with 200 mobs. A coarse timer slack on the test process alone turns the polling into sleeping.
VANILLA_TIMER_SLACK_NS=5000000
calm_vanilla() {
    local t
    for t in /proc/"$1"/task/*; do
        echo "$VANILLA_TIMER_SLACK_NS" >"/proc/${t##*/}/timerslack_ns" 2>/dev/null
    done
    for t in /proc/"$1"/task/*; do
        [ "$(cat "$t/comm" 2>/dev/null)" = 'Server thread' ] || continue
        [ "$(cat "/proc/${t##*/}/timerslack_ns")" = "$VANILLA_TIMER_SLACK_NS" ] && return 0
    done
    fail "cannot set the timer slack of vanilla's tick thread"; exit 1
}

# CPU of the threads that do vanilla's per-tick work: the tick itself and the network encoding. The JIT compiler and GC threads
# dwarf it (an idle JVM can cost more CPU than a busy one), which made process CPU useless. Leaving GC out favours vanilla.
vanilla_cpu_ms() {
    local t
    for t in /proc/"$1"/task/*; do
        case "$(cat "$t/comm" 2>/dev/null)" in
            'Server thread'|'Netty '*) sed 's/.*) //' "$t/stat" 2>/dev/null ;;
        esac
    done | awk -v hz="$(getconf CLK_TCK)" '{ s += $12 + $13 } END { print s * 1000 / hz }'
}

# build_server <out>: copies PERF_SRV if set, else compiles the server.
build_server() {
    if [ -n "${PERF_SRV:-}" ]; then
        cp "$PERF_SRV" "$1"
    else
        "$FIRNC" --opt-level=release-safe -o "$1" demos/mcsrv/main.fi 2>"$1.err" || { fail "compile mcsrv"; head -5 "$1.err"; exit 1; }
    fi
}

# start_firn <binary> <port> <log>: sets FPID once the server listens.
start_firn() {
    "$1" --port "$2" --spawning 2 --mode 1 >"$3" 2>&1 &
    FPID=$!
    for _ in $(seq 1 250); do grep -q listening "$3" && return 0; sleep 0.02; done
    fail "mcsrv did not start"; exit 1
}

# op_offline <vanilla dir> <player>: written before the start, so the setup commands of the bot are allowed from its first tick.
op_offline() {
    python3 -I - "$2" >"$1/ops.json" <<'PY'
import hashlib, json, sys, uuid
digest = hashlib.md5(('OfflinePlayer:' + sys.argv[1]).encode()).digest()
print(json.dumps([{'uuid': str(uuid.UUID(bytes=digest, version=3)), 'name': sys.argv[1], 'level': 4, 'bypassesPlayerLimit': False}]))
PY
}

# wait_line <file> <pattern> <seconds>
wait_line() {
    for _ in $(seq 1 $(($3 * 5))); do grep -q "$2" "$1" 2>/dev/null && return 0; sleep 0.2; done
    return 1
}

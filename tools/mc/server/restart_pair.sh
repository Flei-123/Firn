# tools/mc/server/restart_pair.sh -- sourced by restart gates: vanilla 1.20.1 and firnmc-server live twice each (write, stop,
# read) with the same bot (PHASES names other lives, e.g. a single "run"; EXTRA_PROPS adds a server property). The caller sets BOT (script in this folder) and BOT_NAME, then calls restart_pair.
cd "$(dirname "${BASH_SOURCE[0]}")/../../.."
REPO=$(pwd)
. tools/testkit/firnc.sh
export FIRNLIB="$REPO/lib"
JARS=${MC_JARS:-/root/.w5/jars}
DATA=${MC_WORLDGEN:-$REPO/tools/mcgen/worldgen/1.20.1}
TOOLS="$REPO/tools/mc/server"
W=$(mktemp -d)
SPID=""
cleanup() { exec 3>&- 2>/dev/null; [ -n "$SPID" ] && { kill "$SPID" 2>/dev/null; sleep 1; kill -9 "$SPID" 2>/dev/null; }; rm -rf "$W"; }
trap cleanup EXIT
free_port() { python3 -I -c 'import socket;s=socket.socket();s.bind(("127.0.0.1",0));print(s.getsockname()[1])'; }
fail() { echo "  FAIL  $1"; exit 1; }

# One server life: start, make the bot op, let it work, stop from the console (which saves).
life() { # server phase
    local server=$1 phase=$2 port log="$W/$1-$2.log"
    port=$(free_port)
    printf 'server-ip=127.0.0.1\nserver-port=%s\nonline-mode=false\nwhite-list=false\ngamemode=creative\ndifficulty=easy\nview-distance=4\nsimulation-distance=4\nspawn-protection=0\nenforce-secure-profile=false\nlevel-seed=5\nlevel-type=minecraft\\:normal\ngenerate-structures=false\nworldgen-data=%s\n' \
        "$port" "$DATA" > "$W/$server/server.properties"
    [ -z "${EXTRA_PROPS:-}" ] || echo "$EXTRA_PROPS" >> "$W/$server/server.properties"
    if [ "$server" = vanilla ]; then
        echo "eula=true" > "$W/vanilla/eula.txt"
        ( cd "$W/vanilla" && exec java -Xmx1G -jar "$JARS/server-1.20.1.jar" --nogui < "$W/in" > "$log" 2>&1 ) &
    else
        ( cd "$W/firn" && exec "$W/fmc" nogui --protocol 763 --port "$port" < "$W/in" > "$log" 2>&1 ) &
    fi
    SPID=$!
    for i in $(seq 1 180); do grep -aq 'Done (' "$log" 2>/dev/null && break; sleep 1; done
    grep -aq 'Done (' "$log" || { tail -n 5 "$log"; fail "$server does not start"; }
    grep -aq 'non-persistent' "$log" && fail "$server did not open a generated world"
    timeout 220 node "$TOOLS/$BOT" 127.0.0.1 "$port" "$phase" > "$W/$server-$phase.txt" 2>"$W/$server-$phase.err" &
    local bot=$!
    for i in $(seq 1 300); do grep -aq "$BOT_NAME joined" "$log" && break; sleep 0.2; done
    echo "op $BOT_NAME" >&3
    wait $bot
    echo stop >&3
    for i in $(seq 1 90); do kill -0 "$SPID" 2>/dev/null || break; sleep 1; done
    kill -9 "$SPID" 2>/dev/null && echo "  WARN  $server had to be killed"
    wait $SPID 2>/dev/null; SPID=""
}

# after_life is an optional hook of the caller (server phase).
restart_pair() {
    $FIRNC -o "$W/fmc" demos/firnmc-server/main.fi 2>"$W/err" || { head -5 "$W/err"; fail "compile firnmc-server"; }
    mkdir -p "$W/vanilla" "$W/firn"
    mkfifo "$W/in"; exec 3<>"$W/in"
    local server phase
    for server in vanilla firn; do
        for phase in ${PHASES:-write read}; do
            life $server $phase
            ! declare -F after_life >/dev/null || after_life $server $phase
        done
    done
}

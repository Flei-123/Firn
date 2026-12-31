#!/usr/bin/env bash
# tools/mc/server/mob_populate_run.sh -- the animals of a freshly generated world vs vanilla 1.20.1: the same bot joins both
#   servers on one seed and check_mob_populate.cjs pairs up the animals the generator placed around the origin. About four minutes.
#   MOB_KEEP=<dir> keeps the recordings.
set -uo pipefail
cd "$(dirname "$0")/../../.."
REPO=$(pwd)
. tools/testkit/firnc.sh
export FIRNLIB="$REPO/lib"
JARS=${MC_JARS:-/root/.w5/jars}
DATA=${MC_WORLDGEN:-$REPO/tools/mcgen/worldgen/1.20.1}
SEED=${MOB_SEED:-5}
TOOLS="$REPO/tools/mc/server"
W=$(mktemp -d)
SPID=""
cleanup() { exec 3>&- 2>/dev/null; [ -n "$SPID" ] && { kill "$SPID" 2>/dev/null; sleep 1; kill -9 "$SPID" 2>/dev/null; }; rm -rf "$W"; }
trap cleanup EXIT
free_port() { python3 -I -c 'import socket;s=socket.socket();s.bind(("127.0.0.1",0));print(s.getsockname()[1])'; }
fail() { echo "  FAIL  $1"; exit 1; }
$FIRNC -o "$W/fmc" demos/firnmc-server/main.fi 2>"$W/err" || { head -5 "$W/err"; fail "compile firnmc-server"; }
mkdir -p "$W/vanilla" "$W/firn"
mkfifo "$W/in"; exec 3<>"$W/in"

# One server life: start, make the bot op, let it work, stop from the console (which saves).
life() { # server phase
    local server=$1 port log="$W/$1.log"
    port=$(free_port)
    printf 'server-ip=127.0.0.1\nserver-port=%s\nonline-mode=false\nwhite-list=false\ngamemode=creative\ndifficulty=easy\nview-distance=8\nsimulation-distance=8\nspawn-protection=0\nenforce-secure-profile=false\nlevel-seed=%s\nlevel-type=minecraft\\:normal\ngenerate-structures=false\nworldgen-data=%s\n' \
        "$port" "$SEED" "$DATA" > "$W/$server/server.properties"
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
    # Before the bot joins: natural spawning near a player would add animals the generator did not place.
    echo "gamerule doMobSpawning false" >&3
    node "$TOOLS/bot_mob_populate.cjs" 127.0.0.1 "$port" > "$W/$server.json" 2>"$W/$server.err" &
    local bot=$!
    for i in $(seq 1 300); do grep -aq 'MobBot joined' "$log" && break; sleep 0.2; done
    echo "op MobBot" >&3
    wait $bot
    echo stop >&3
    for i in $(seq 1 90); do kill -0 "$SPID" 2>/dev/null || break; sleep 1; done
    kill -9 "$SPID" 2>/dev/null && echo "  WARN  $server had to be killed"
    wait $SPID 2>/dev/null; SPID=""
}
life vanilla
life firn
[ -n "${MOB_KEEP:-}" ] && mkdir -p "$MOB_KEEP" && cp "$W"/*.json "$W"/*.err "$W"/*.log "$MOB_KEEP"/ 2>/dev/null
ERR=0
node "$TOOLS/check_mob_populate.cjs" "$W/vanilla.json" "$W/firn.json" || ERR=1
echo "negative control (a world without animals must fail):"
FALSIFIED=$(node "$TOOLS/check_mob_populate.cjs" "$W/vanilla.json" "$W/firn.json" --falsify)
if grep -q "FAIL  firn matches vanilla" <<< "$FALSIFIED"; then echo "  ok    falsified value detected"
else echo "  FAIL  falsified value not detected"; ERR=1; fi
exit $ERR

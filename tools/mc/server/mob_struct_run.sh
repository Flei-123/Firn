#!/usr/bin/env bash
# tools/mc/server/mob_struct_run.sh -- structure spawn lists vs vanilla 1.20.1 on a generated world: the same bot visits a
#   swamp hut, monument, outpost and fortress on both servers, then again after both were stopped and restarted.
#   MOB_KEEP=<dir> keeps the recordings, MOB_SEED another world, MOB_SRV a built server.
set -uo pipefail
cd "$(dirname "$0")/../../.."
REPO=$(pwd)
. tools/testkit/firnc.sh
export FIRNLIB="$REPO/lib"
JARS=${MC_JARS:-/root/.w5/jars}
SEED=${MOB_SEED:-5}
TOOLS="$REPO/tools/mc/server"
W=$(mktemp -d)
SPID=""
cleanup() {
    exec 3>&- 2>/dev/null
    [ -n "$SPID" ] && { kill "$SPID" 2>/dev/null; sleep 1; kill -9 "$SPID" 2>/dev/null; }
    [ -n "${MOB_KEEP:-}" ] && mkdir -p "$MOB_KEEP" && cp "$W"/*.json "$W"/*.err "$W"/*.log "$MOB_KEEP"/ 2>/dev/null
    rm -rf "$W"
}
trap cleanup EXIT
free_port() { python3 -I -c 'import socket;s=socket.socket();s.bind(("127.0.0.1",0));print(s.getsockname()[1])'; }
fail() { echo "  FAIL  $1"; exit 1; }
if [ -n "${MOB_SRV:-}" ]; then cp "$MOB_SRV" "$W/fmc"
else $FIRNC -o "$W/fmc" demos/firnmc-server/main.fi 2>"$W/err" || { head -5 "$W/err"; fail "compile firnmc-server"; }; fi
# The structures come from the user's jar, the rest of the generator data from the repository.
DATA="$W/data"
cp -r tools/mcgen/worldgen/1.20.1 "$DATA"
bash tools/mc/wgen/extract_struct_data.sh "$JARS/server-1.20.1.jar" "$DATA" || fail "extract structure data"
mkdir -p "$W/vanilla" "$W/firn"
mkfifo "$W/in"; exec 3<>"$W/in"

# One server life: start, make the bot op, let it work, stop from the console (which saves).
life() { # server phase [sites]
    local server=$1 phase=$2 port log="$W/$1-$2.log"
    shift 2
    port=$(free_port)
    printf 'server-ip=127.0.0.1\nserver-port=%s\nonline-mode=false\nwhite-list=false\ngamemode=creative\ndifficulty=hard\nview-distance=8\nsimulation-distance=8\nspawn-protection=0\nenforce-secure-profile=false\nlevel-seed=%s\nlevel-type=minecraft\\:normal\ngenerate-structures=true\nworldgen-data=%s\n' \
        "$port" "$SEED" "$DATA" > "$W/$server/server.properties"
    if [ "$server" = vanilla ]; then
        echo "eula=true" > "$W/vanilla/eula.txt"
        ( cd "$W/vanilla" && exec java -Xmx2G -jar "$JARS/server-1.20.1.jar" --nogui < "$W/in" > "$log" 2>&1 ) &
    else
        ( cd "$W/firn" && exec "$W/fmc" nogui --protocol 763 --port "$port" < "$W/in" > "$log" 2>&1 ) &
    fi
    SPID=$!
    for i in $(seq 1 300); do grep -aq 'Done (' "$log" 2>/dev/null && break; sleep 1; done
    grep -aq 'Done (' "$log" || { tail -n 5 "$log"; fail "$server does not start"; }
    grep -aq 'non-persistent' "$log" && fail "$server did not open a generated world"
    node "$TOOLS/bot_mobstruct.cjs" 127.0.0.1 "$port" "$phase" "$@" > "$W/$server-$phase.json" 2>"$W/$server-$phase.err" &
    local bot=$!
    for i in $(seq 1 300); do grep -aq 'MobBot joined' "$log" && break; sleep 0.2; done
    echo "op MobBot" >&3
    wait $bot
    echo stop >&3
    for i in $(seq 1 120); do kill -0 "$SPID" 2>/dev/null || break; sleep 1; done
    kill -9 "$SPID" 2>/dev/null && echo "  WARN  $server had to be killed"
    wait $SPID 2>/dev/null; SPID=""
}
for phase in first restart; do
    SITES=()
    [ "$phase" = restart ] && SITES=("$W/vanilla-first.json")
    life vanilla $phase ${SITES[@]+"${SITES[@]}"}
    life firn $phase "$W/vanilla-first.json"
done
for server in vanilla firn; do
    node -e 'const fs=require("fs");const [a,b]=process.argv.slice(1).map((f)=>JSON.parse(fs.readFileSync(f,"utf8")));
process.stdout.write(JSON.stringify({errors:[...a.errors,...b.errors],facts:{...a.facts,...b.facts}}))' \
        "$W/$server-first.json" "$W/$server-restart.json" > "$W/$server.json" || fail "no recording of $server"
done
ERR=0
node "$TOOLS/mob_judge.cjs" "$W/vanilla.json" "$W/firn.json" || ERR=1
echo "negative control (a falsified fact must fail):"
FALSIFIED=$(node "$TOOLS/mob_judge.cjs" "$W/vanilla.json" "$W/firn.json" --falsify)
if grep 'FAIL .*falsified' >/dev/null <<< "$FALSIFIED"; then echo "  ok    falsified value detected"
else echo "  FAIL  falsified value not detected"; ERR=1; fi
exit $ERR

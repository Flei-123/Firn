#!/usr/bin/env bash
# tools/mc/server/itemrec_run.sh -- enchanted, named items in a chest cart, chest boat, armour stand, frame, allay and a thrown
#   trident survive a restart like in vanilla 1.20.1. An edited vanilla line must be detected. ITEMREC_KEEP=<dir> keeps the logs.
set -uo pipefail
cd "$(dirname "$0")/../../.."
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
$FIRNC -o "$W/fmc" demos/firnmc-server/main.fi 2>"$W/err" || { head -5 "$W/err"; fail "compile firnmc-server"; }
mkdir -p "$W/vanilla" "$W/firn"
mkfifo "$W/in"; exec 3<>"$W/in"

# One server life: start, make the bot op, let it work, stop from the console (which saves).
life() { # server phase
    local server=$1 phase=$2 port log="$W/$1-$2.log"
    port=$(free_port)
    printf 'server-ip=127.0.0.1\nserver-port=%s\nonline-mode=false\nwhite-list=false\ngamemode=creative\ndifficulty=easy\nview-distance=4\nsimulation-distance=4\nspawn-protection=0\nenforce-secure-profile=false\nlevel-seed=5\nlevel-type=minecraft\\:normal\ngenerate-structures=false\nworldgen-data=%s\n' \
        "$port" "$DATA" > "$W/$server/server.properties"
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
    timeout 200 node "$TOOLS/itemrec_bot.cjs" 127.0.0.1 "$port" "$phase" > "$W/$server-$phase.txt" 2>"$W/$server-$phase.err" &
    local bot=$!
    for i in $(seq 1 300); do grep -aq 'Boater joined' "$log" && break; sleep 0.2; done
    echo "op Boater" >&3
    wait $bot
    echo stop >&3
    for i in $(seq 1 90); do kill -0 "$SPID" 2>/dev/null || break; sleep 1; done
    kill -9 "$SPID" 2>/dev/null && echo "  WARN  $server had to be killed"
    wait $SPID 2>/dev/null; SPID=""
}
for server in vanilla firn; do life $server write; life $server read; done
[ -n "${ITEMREC_KEEP:-}" ] && mkdir -p "$ITEMREC_KEEP" && cp "$W"/*.txt "$W"/*.err "$W"/*.log "$ITEMREC_KEEP"/ 2>/dev/null
ERR=0
echo "vanilla:"; cat "$W/vanilla-read.txt"
# Six holders, all with their enchantment: fewer means the scenario failed, not that the servers agree.
[ "$(grep -c Enchantments "$W/vanilla-read.txt")" -eq 6 ] || { echo "  FAIL  vanilla did not keep all six items"; ERR=1; }
if diff "$W/vanilla-read.txt" "$W/firn-read.txt" >"$W/diff"; then echo "  ok    firn matches vanilla"
else echo "  FAIL  firn differs (< vanilla, > firn):"; cat "$W/diff"; ERR=1; fi
sed '1s/Cart/Lost/' "$W/vanilla-read.txt" >"$W/neg.txt"
diff "$W/neg.txt" "$W/firn-read.txt" >"$W/neg.diff"
if grep -q '^< chest_minecart .*Lost' "$W/neg.diff"; then echo "  ok    negative control detected"
else echo "  FAIL  negative control not detected"; ERR=1; fi
exit $ERR

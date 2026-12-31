#!/usr/bin/env bash
# tools/mc/server/mob_run777.sh [species,...] -- mobs for protocol 777 (26.3): vanilla and firnmc-server get the same bot, which summons the
#   species and drops a pig to its death; check_mobs777.cjs compares type ids and health. MOB_KEEP=<dir> keeps the recordings.
set -uo pipefail
cd "$(dirname "$0")/../../.."
FIRNC=${FIRNC:-$(bash tools/mc/firnc.sh)}
export FIRNLIB="$PWD/lib"
JARS=${MC_JARS:-/root/.w5/jars}
JDK=${JDK25:-/root/tools/jdk25}
TOOLS="$PWD/tools/mc/server"
SPECIES=${1:-pig,cow,sheep,chicken,zombie}
W=$(mktemp -d)
VPID=""; FPID=""
cleanup() { exec 3>&- 4>&- 2>/dev/null; for p in $VPID $FPID; do kill "$p" 2>/dev/null; done; sleep 1; for p in $VPID $FPID; do kill -9 "$p" 2>/dev/null; done; rm -rf "$W"; }
trap cleanup EXIT
ERR=0
free_port() { python3 -I -c 'import socket;s=socket.socket();s.bind(("127.0.0.1",0));print(s.getsockname()[1])'; }
VPORT=$(free_port); FPORT=$(free_port)
$FIRNC --opt-level=dev-fast -o "$W/fmc" demos/firnmc-server/main.fi 2>"$W/err" || { head -10 "$W/err"; echo "  FAIL  firnmc-server does not compile"; exit 1; }
mkdir -p "$W/vanilla" "$W/firn"
printf 'online-mode=false\nwhite-list=false\nserver-port=%s\nlevel-type=minecraft\\:flat\nview-distance=6\nsimulation-distance=6\nspawn-protection=0\nenforce-secure-profile=false\ngenerate-structures=false\ngamemode=creative\n' "$VPORT" > "$W/vanilla/server.properties"
echo "eula=true" > "$W/vanilla/eula.txt"
printf 'gamemode=creative\nwhite-list=false\nview-distance=6\n' > "$W/firn/server.properties"
mkfifo "$W/vin" "$W/fin"; exec 3<>"$W/vin" 4<>"$W/fin"
( cd "$W/vanilla" && exec "$JDK/bin/java" -Xmx1G -jar "$JARS/server-26.3.jar" --nogui < "$W/vin" > ../vanilla.log 2>&1 ) &
VPID=$!
( cd "$W/firn" && exec "$W/fmc" nogui --protocol 777 --port "$FPORT" < "$W/fin" > ../firn.log 2>&1 ) &
FPID=$!
# The bot is made op the moment it is in, both servers have a console for that.
play() { # name port console-fd
    node "$TOOLS/bot777_mobs.cjs" 127.0.0.1 "$2" "$SPECIES" > "$W/$1.json" 2>"$W/$1.err" &
    local bot=$!
    for i in $(seq 1 300); do grep -q 'MobBot joined' "$W/$1.log" && break; sleep 0.2; done
    echo "op MobBot" >&"$3"
    wait $bot
}
for name in vanilla firn; do
    for i in $(seq 1 180); do grep -q 'Done (' "$W/$name.log" 2>/dev/null && break; sleep 1; done
    grep -q 'Done (' "$W/$name.log" || { echo "  FAIL  $name server did not start"; exit 1; }
done
play vanilla "$VPORT" 3
play firn "$FPORT" 4
[ -n "${MOB_KEEP:-}" ] && mkdir -p "$MOB_KEEP" && cp "$W"/*.json "$W"/*.err "$W"/*.log "$MOB_KEEP"/ 2>/dev/null
node "$TOOLS/check_mobs777.cjs" "$W/vanilla.json" "$W/firn.json" || ERR=1
echo "negative control (falsified pig type must fail):"
FALSIFIED=$(node "$TOOLS/check_mobs777.cjs" "$W/vanilla.json" "$W/firn.json" --falsify)
if grep -q "FAIL  pig: entity type" <<< "$FALSIFIED"; then echo "  ok    falsified value detected"
else echo "  FAIL  falsified value not detected"; ERR=1; fi
echo stop >&3; echo stop >&4
for i in $(seq 1 30); do kill -0 "$VPID" 2>/dev/null || break; sleep 1; done
exit $ERR

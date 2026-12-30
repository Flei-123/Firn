#!/usr/bin/env bash
# tools/mc/server/mob_run.sh -- mobs vs vanilla 1.20.1: the same creative bot (spawn eggs, fall, milk, shear, hit, kill) against both servers on a
#   flat world at noon; check_mob.cjs compares the packets and must reject a falsified health value.
set -uo pipefail
cd "$(dirname "$0")/../../.."
REPO=$(pwd)
FIRNC=${FIRNC:-$(bash tools/mc/firnc.sh)}
export FIRNLIB="$REPO/lib"
JARS=${MC_JARS:-/root/.w5/jars}
TOOLS="$REPO/tools/mc/server"
W=$(mktemp -d)
VPID=""; FPID=""
cleanup() { exec 3>&- 2>/dev/null; for p in $VPID $FPID; do kill "$p" 2>/dev/null; done; sleep 1; for p in $VPID $FPID; do kill -9 "$p" 2>/dev/null; done; rm -rf "$W"; }
trap cleanup EXIT
ERR=0
free_port() { python3 -I -c 'import socket;s=socket.socket();s.bind(("127.0.0.1",0));print(s.getsockname()[1])'; }
VPORT=$(free_port); FPORT=$(free_port)
mkdir -p "$W/vanilla"
cat > "$W/vanilla/server.properties" <<PROPS
online-mode=false
server-port=$VPORT
level-type=flat
view-distance=8
simulation-distance=8
spawn-protection=0
enforce-secure-profile=false
generate-structures=false
gamemode=creative
force-gamemode=true
PROPS
echo "eula=true" > "$W/vanilla/eula.txt"
mkfifo "$W/vanilla/in"; exec 3<>"$W/vanilla/in"
( cd "$W/vanilla" && exec java -Xmx1G -jar "$JARS/server-1.20.1.jar" --nogui < "$W/vanilla/in" > server.out 2>&1 ) &
VPID=$!
$FIRNC -o "$W/mcsrv" demos/mcsrv/main.fi 2>"$W/err" || { echo "  FAIL  compile mcsrv"; head -5 "$W/err"; exit 1; }
for i in $(seq 1 120); do grep -q 'Done (' "$W/vanilla/server.out" 2>/dev/null && break; sleep 1; done
grep -q 'Done (' "$W/vanilla/server.out" || { echo "  FAIL  vanilla server did not start"; exit 1; }
# Firn starts in daylight and has no time command, so vanilla is put at noon; no natural spawns, no stray animals.
printf 'gamerule doMobSpawning false\ngamerule doDaylightCycle false\ntime set noon\nkill @e[type=!player]\n' >&3
"$W/mcsrv" --port "$FPORT" --mode 1 --ticks 1600 > "$W/f.out" 2>&1 &
FPID=$!
sleep 2
node "$TOOLS/bot_mob.cjs" 127.0.0.1 "$VPORT" > "$W/vanilla.json" 2>"$W/vbot.err"
node "$TOOLS/bot_mob.cjs" 127.0.0.1 "$FPORT" > "$W/firn.json" 2>"$W/fbot.err"
node "$TOOLS/check_mob.cjs" "$W/vanilla.json" "$W/firn.json" || ERR=1
echo "negative control (falsified health must fail):"
# A crashing checker also exits non-zero, so the complaint itself has to be there.
FALSIFIED=$(node "$TOOLS/check_mob.cjs" "$W/vanilla.json" "$W/firn.json" --falsify)
if grep -q "FAIL  pig: health" <<< "$FALSIFIED"; then echo "  ok    falsified value detected"
else echo "  FAIL  falsified value not detected"; ERR=1; fi
echo stop >&3
wait $VPID 2>/dev/null
[ -n "${MOB_KEEP:-}" ] && mkdir -p "$MOB_KEEP" && cp "$W"/*.json "$W"/*.err "$W"/f.out "$MOB_KEEP"/ 2>/dev/null
exit $ERR

#!/usr/bin/env bash
# tools/mc/server/vitals_run.sh [damage|hazard|hunger|death|dig|world|blast] -- the player's body against vanilla 1.20.1: the same bot runs on both servers and what each
# tells it (health, damage, death, effects, sounds, ...) is compared per scenario. VITALS_KEEP=<dir> keeps the recordings.
set -uo pipefail
cd "$(dirname "$0")/../../.."
REPO=$(pwd)
FIRNC=${FIRNC:-$(bash tools/mc/firnc.sh)}
export FIRNLIB="$REPO/lib"
JARS=${MC_JARS:-/root/.w5/jars}
JAVA=${MC_JAVA:-java}
TOOLS="$REPO/tools/mc/server"
STAGE=${1:-damage}
BOT="$TOOLS/bot_$STAGE.cjs"
[ -f "$BOT" ] || { echo "usage: vitals_run.sh [damage|hazard|hunger|death|dig|world|blast]"; exit 2; }
W=$(mktemp -d)
VPID=""; FPID=""
cleanup() { exec 3>&- 2>/dev/null; for p in $VPID $FPID; do kill "$p" 2>/dev/null; done; sleep 1; for p in $VPID $FPID; do kill -9 "$p" 2>/dev/null; done; rm -rf "$W"; }
trap cleanup EXIT
ERR=0
free_port() { python3 -I -c 'import socket;s=socket.socket();s.bind(("127.0.0.1",0));print(s.getsockname()[1])'; }
VPORT=$(free_port); FPORT=$(free_port)
# VITALS_SRV=<binary> tests an already built server, so the tree may change while the gate runs.
if [ -n "${VITALS_SRV:-}" ]; then
    cp "$VITALS_SRV" "$W/mcsrv"
else
    $FIRNC -o "$W/mcsrv" demos/mcsrv/main.fi 2>"$W/err" || { echo "  FAIL  compile mcsrv"; head -5 "$W/err"; exit 1; }
fi
mkdir -p "$W/vanilla"
cat > "$W/vanilla/server.properties" <<PROPS
online-mode=false
server-port=$VPORT
level-type=flat
view-distance=8
simulation-distance=4
spawn-protection=0
enforce-secure-profile=false
spawn-monsters=false
spawn-animals=false
spawn-npcs=false
generate-structures=false
gamemode=survival
difficulty=easy
PROPS
echo "eula=true" > "$W/vanilla/eula.txt"
mkfifo "$W/vanilla/in"; exec 3<>"$W/vanilla/in"
( cd "$W/vanilla" && exec "$JAVA" -Xmx1G -jar "$JARS/server-1.20.1.jar" --nogui < "$W/vanilla/in" > server.out 2>&1 ) &
VPID=$!
for i in $(seq 1 180); do grep -q 'Done (' "$W/vanilla/server.out" 2>/dev/null && break; sleep 1; done
grep -q 'Done (' "$W/vanilla/server.out" || { echo "  FAIL  vanilla server did not start"; exit 1; }
"$W/mcsrv" --port "$FPORT" --mode 0 --ticks 8000 > "$W/f.out" 2>&1 &
FPID=$!
sleep 2
node "$BOT" 127.0.0.1 "$VPORT" > "$W/vanilla.json" 2>"$W/vbot.err" &
VBOT=$!
# Op only once the player is known, else vanilla ops a differently spelled offline id.
for i in $(seq 1 360); do grep -q 'VitBot joined' "$W/vanilla/server.out" && break; sleep 0.5; done
echo "op VitBot" >&3
node "$BOT" 127.0.0.1 "$FPORT" > "$W/firn.json" 2>"$W/fbot.err"
wait $VBOT
[ -n "${VITALS_KEEP:-}" ] && mkdir -p "$VITALS_KEEP" && cp "$W"/*.json "$W"/*.err "$W"/f.out "$W"/vanilla/server.out "$VITALS_KEEP"/ 2>/dev/null
echo "vanilla:"; node "$TOOLS/check_vitals.cjs" "$W/vanilla.json" || ERR=1
echo "firn vs vanilla:"; node "$TOOLS/check_vitals.cjs" "$W/firn.json" "$W/vanilla.json" || ERR=1
echo "negative control (skewed reference must fail):"
if node "$TOOLS/check_vitals.cjs" "$W/firn.json" "$W/vanilla.json" wrong >/dev/null; then echo "  FAIL  skew not detected"; ERR=1; else echo "  ok    skew detected"; fi
# A loaded vanilla server can hang in its shutdown; the exit trap kills it.
echo stop >&3
for i in $(seq 1 60); do kill -0 "$VPID" 2>/dev/null || break; sleep 1; done
exit $ERR

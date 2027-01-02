#!/usr/bin/env bash
# tools/mc/server/mob_arms_run.sh -- projectiles and the armed species vs vanilla 1.20.1 on a flat world: the same bot runs on both
#   servers at once and check_mob_arms.cjs judges the measurements. About four minutes.
#   MOB_KEEP=<dir> keeps the recordings, MOB_SRV=<binary> takes a built server.
#   PAIR_BOT, PAIR_CHECK, PAIR_FALSIFIED run another scenario on the same two servers (ranged_run.sh).
set -uo pipefail
cd "$(dirname "$0")/../../.."
REPO=$(pwd)
. tools/testkit/firnc.sh
export FIRNLIB="$REPO/lib"
JARS=${MC_JARS:-/root/.w5/jars}
TOOLS="$REPO/tools/mc/server"
BOT="$TOOLS/${PAIR_BOT:-bot_mob_arms.cjs}"
CHECK="$TOOLS/${PAIR_CHECK:-check_mob_arms.cjs}"
FALSIFIED_LINE=${PAIR_FALSIFIED:-FAIL  firn: creeper blast breaks blocks}
W=$(mktemp -d)
VPID=""; FPID=""
cleanup() { exec 3>&- 2>/dev/null; for p in $VPID $FPID; do kill "$p" 2>/dev/null; done; sleep 1; for p in $VPID $FPID; do kill -9 "$p" 2>/dev/null; done; rm -rf "$W"; }
trap cleanup EXIT
ERR=0
free_port() { python3 -I -c 'import socket;s=socket.socket();s.bind(("127.0.0.1",0));print(s.getsockname()[1])'; }
VPORT=$(free_port); FPORT=$(free_port)
if [ -n "${MOB_SRV:-}" ]; then
    cp "$MOB_SRV" "$W/mcsrv"
else
    $FIRNC -o "$W/mcsrv" demos/mcsrv/main.fi 2>"$W/err" || { echo "  FAIL  compile mcsrv"; head -5 "$W/err"; exit 1; }
fi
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
difficulty=easy
PROPS
echo "eula=true" > "$W/vanilla/eula.txt"
mkfifo "$W/vanilla/in"; exec 3<>"$W/vanilla/in"
( cd "$W/vanilla" && exec java -Xmx1G -jar "$JARS/server-1.20.1.jar" --nogui < "$W/vanilla/in" > server.out 2>&1 ) &
VPID=$!
for i in $(seq 1 180); do grep -q 'Done (' "$W/vanilla/server.out" 2>/dev/null && break; sleep 1; done
grep -q 'Done (' "$W/vanilla/server.out" || { echo "  FAIL  vanilla server did not start"; exit 1; }
# Before the bot joins: slimes of the flat world would kill it.
printf 'gamerule doMobSpawning false\nkill @e[type=!player]\n' >&3
"$W/mcsrv" --port "$FPORT" --spawning 2 --mode 1 --ticks 40000 > "$W/f.out" 2>&1 &
FPID=$!
sleep 2
node "$BOT" 127.0.0.1 "$VPORT" > "$W/vanilla.json" 2>"$W/vbot.err" &
VBOT=$!
# Op only once the player is known, else vanilla ops a differently spelled offline id.
for i in $(seq 1 360); do grep -q 'MobBot joined' "$W/vanilla/server.out" && break; sleep 0.5; done
echo "op MobBot" >&3
node "$BOT" 127.0.0.1 "$FPORT" > "$W/firn.json" 2>"$W/fbot.err"
wait $VBOT
[ -n "${MOB_KEEP:-}" ] && mkdir -p "$MOB_KEEP" && cp "$W"/*.json "$W"/*.err "$W"/f.out "$W"/vanilla/server.out "$MOB_KEEP"/ 2>/dev/null
node "$CHECK" "$W/vanilla.json" "$W/firn.json" || ERR=1
echo "negative control (a falsified value must fail):"
# A crashing checker also exits non-zero, so the complaint itself has to be there.
FALSIFIED=$(node "$CHECK" "$W/vanilla.json" "$W/firn.json" --falsify)
if grep -q "$FALSIFIED_LINE" <<< "$FALSIFIED"; then echo "  ok    falsified value detected"
else echo "  FAIL  falsified value not detected"; ERR=1; fi
# A loaded vanilla server can hang in its shutdown; the exit trap kills it.
echo stop >&3
for i in $(seq 1 60); do kill -0 "$VPID" 2>/dev/null || break; sleep 1; done
exit $ERR

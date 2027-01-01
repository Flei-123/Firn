#!/usr/bin/env bash
# tools/mc/server/box_run.sh -- containers of the Firn server against the REAL vanilla server of the same protocol with the same node bot: crafting table,
# chest, double chest, breaking, other boxes, furnace with tick timing, hopper/dropper/dispenser, survival mining drops.
# Env: BOX_PROTOCOL=763|777  BOX_BOT=bot_place_core.cjs (block placement core instead of the containers)  BOX_ONLY=crafting,chest,breaking,others,furnace,comparator,machines,drops  BOX_KEEP=<dir>
# BOX_ANIMALS=true keeps summoned animals alive on both servers.
# BOX_FETCH_JAR=1: the Firn side is firnmc-server without a game jar, which fetches it itself (caller: serverjar_run.sh sets the mirror).
set -uo pipefail
cd "$(dirname "$0")/../../.."
REPO=$(pwd)
. tools/testkit/firnc.sh
export FIRNLIB="$REPO/lib"
JARS=${MC_JARS:-/root/.w5/jars}
TOOLS="$REPO/tools/mc/server"
BOT="$TOOLS/${BOX_BOT:-bot_box.cjs}"
export BOX_PROTOCOL=${BOX_PROTOCOL:-763}
case $BOX_PROTOCOL in
  763) JAR="$JARS/server-1.20.1.jar"; JAVA=${JAVA:-java}; MAIN=demos/mcsrv/main.fi; FLAT=flat ;;
  777) JAR="$JARS/server-26.3.jar"; JAVA=${JAVA:-/root/tools/jdk25/bin/java}; MAIN=demos/firnmc-server/main.fi; FLAT='minecraft\:flat' ;;
  *) echo "  FAIL  unknown BOX_PROTOCOL $BOX_PROTOCOL"; exit 1 ;;
esac
FETCH=${BOX_FETCH_JAR:-}
[ -n "$FETCH" ] && MAIN=demos/firnmc-server/main.fi

W=$(mktemp -d)
VPID=""; FPID=""
cleanup() { exec 3>&- 4>&- 2>/dev/null; for p in $VPID $FPID; do kill "$p" 2>/dev/null; done; sleep 1; for p in $VPID $FPID; do kill -9 "$p" 2>/dev/null; done; rm -rf "$W"; }
trap cleanup EXIT
ERR=0
free_port() { python3 -I -c 'import socket;s=socket.socket();s.bind(("127.0.0.1",0));print(s.getsockname()[1])'; }
VPORT=$(free_port); FPORT=$(free_port)
mkdir -p "$W/vanilla" "$W/firn"
cat > "$W/vanilla/server.properties" <<PROPS
online-mode=false
server-port=$VPORT
level-type=$FLAT
view-distance=8
simulation-distance=4
spawn-protection=0
enforce-secure-profile=false
white-list=false
enforce-whitelist=false
spawn-monsters=false
difficulty=peaceful
spawn-animals=${BOX_ANIMALS:-false}
spawn-npcs=false
generate-structures=false
gamemode=creative
PROPS
cp "$W/vanilla/server.properties" "$W/firn/server.properties"
if [ -n "$FETCH" ]; then echo "eula=true" > "$W/firn/eula.txt"; else echo "game-jar=$JAR" >> "$W/firn/server.properties"; fi
echo "eula=true" > "$W/vanilla/eula.txt"
# The mining cases switch the game mode, so both servers must know the bot as an operator.
python3 -I -c 'import hashlib,uuid,json
b=bytearray(hashlib.md5(b"OfflinePlayer:BoxBot").digest());b[6]=(b[6]&15)|0x30;b[8]=(b[8]&0x3f)|0x80
print(json.dumps([{"uuid":str(uuid.UUID(bytes=bytes(b))),"name":"BoxBot","level":4,"bypassesPlayerLimit":False}]))' > "$W/vanilla/ops.json"
cp "$W/vanilla/ops.json" "$W/firn/ops.json"
mkfifo "$W/vanilla/in" "$W/firn/in"; exec 3<>"$W/vanilla/in" 4<>"$W/firn/in"
( cd "$W/vanilla" && exec "$JAVA" -Xmx1G -jar "$JAR" --nogui < "$W/vanilla/in" > server.out 2>&1 ) &
VPID=$!
$FIRNC -o "$W/mcsrv" $MAIN 2>"$W/err" || { echo "  FAIL  compile $MAIN"; head -5 "$W/err"; exit 1; }
for i in $(seq 1 120); do grep -aq 'Done (' "$W/vanilla/server.out" 2>/dev/null && break; sleep 1; done
grep -aq 'Done (' "$W/vanilla/server.out" || { echo "  FAIL  vanilla server did not start"; exit 1; }
node "$BOT" 127.0.0.1 "$VPORT" > "$W/vanilla.json" 2>"$W/vbot.err"
# Started only now: the tick limit of the Firn server must not run out while vanilla is still busy.
if [ $BOX_PROTOCOL = 763 ] && [ -z "$FETCH" ]; then
  "$W/mcsrv" --port "$FPORT" --mode 1 --ticks 12000 --jar "$JAR" --spawning $([ "${BOX_ANIMALS:-false}" = true ] && echo 2 || echo 0) > "$W/f.out" 2>&1 &
else
  ( cd "$W/firn" && exec "$W/mcsrv" nogui --protocol "$BOX_PROTOCOL" --port "$FPORT" < "$W/firn/in" > "$W/f.out" 2>&1 ) &
fi
FPID=$!
sleep 2
# The download comes before the port opens.
if [ -n "$FETCH" ]; then for i in $(seq 1 120); do grep -aq 'Done (' "$W/f.out" && break; sleep 1; done; fi
node "$BOT" 127.0.0.1 "$FPORT" > "$W/firn.json" 2>"$W/fbot.err"
[ $BOX_PROTOCOL = 777 ] && [ -z "${BOX_BOT:-}" ] && echo "  note  survival drops are not compared on 777"
echo "vanilla:"; node "$TOOLS/check_box.cjs" "$W/vanilla.json" || ERR=1
echo "firn vs vanilla:"; node "$TOOLS/check_box.cjs" "$W/firn.json" "$W/vanilla.json" || ERR=1
echo "negative control (wrong expectation must fail):"
node "$TOOLS/check_box.cjs" "$W/firn.json" "$W/vanilla.json" wrong >/dev/null 2>&1
# Exit 1 is a detected difference; anything else (0, or a crash on unreadable input) proves nothing.
if [ $? -eq 1 ]; then echo "  ok    wrong expectation detected"; else echo "  FAIL  wrong expectation not detected"; ERR=1; fi
if [ $ERR -eq 0 ]; then echo "RESULT mc-server-box $BOX_PROTOCOL: ok"; else echo "RESULT mc-server-box $BOX_PROTOCOL: FAIL"; fi
echo stop >&3
wait $VPID 2>/dev/null
[ -n "${BOX_KEEP:-}" ] && mkdir -p "$BOX_KEEP" && cp "$W"/*.json "$W"/*.err "$W"/f.out "$BOX_KEEP"/ 2>/dev/null
exit $ERR

#!/usr/bin/env bash
# tools/mc/server/world_run.sh [snow|rain|ground] -- world rules of the Firn server against vanilla 1.20.1 in a flat world of one biome:
# snow|rain: freezing, snow cover, cauldrons filled by weather or stalactites; ground: bone meal and brushing.  Env: RS_KEEP=<dir>
set -uo pipefail
cd "$(dirname "$0")/../../.."
REPO=$(pwd)
. tools/testkit/firnc.sh
export FIRNLIB="$REPO/lib"
JARS=${MC_JARS:-/root/.w5/jars}
TOOLS="$REPO/tools/mc/server/world"
STAGE=${1:-snow}
case "$STAGE" in
  snow) BIOME=minecraft:snowy_plains; BOT=bot_weather.cjs; CHECK=(check_weather.cjs snow); WRONG_KEY=cauldrons ;;
  rain) BIOME=minecraft:plains; BOT=bot_weather.cjs; CHECK=(check_weather.cjs rain); WRONG_KEY=cauldrons ;;
  ground) BIOME=minecraft:plains; BOT=bot_ground.cjs; CHECK=(check_ground.cjs); WRONG_KEY=brush ;;
  *) echo "usage: world_run.sh [snow|rain|ground]"; exit 2 ;;
esac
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
generator-settings={"biome":"$BIOME","layers":[{"block":"minecraft:bedrock","height":1},{"block":"minecraft:dirt","height":2},{"block":"minecraft:grass_block","height":1}]}
view-distance=8
simulation-distance=8
spawn-protection=0
enforce-secure-profile=false
spawn-monsters=false
spawn-animals=false
spawn-npcs=false
generate-structures=false
gamemode=creative
force-gamemode=true
PROPS
echo "eula=true" > "$W/vanilla/eula.txt"
python3 -I -c 'import hashlib,json,uuid
h=bytearray(hashlib.md5(b"OfflinePlayer:RsBot").digest());h[6]=h[6]&15|48;h[8]=h[8]&63|128
print(json.dumps([{"uuid":str(uuid.UUID(bytes=bytes(h))),"name":"RsBot","level":4}]))' > "$W/vanilla/ops.json"
mkfifo "$W/vanilla/in"; exec 3<>"$W/vanilla/in"
( cd "$W/vanilla" && exec java -Xmx1G -jar "$JARS/server-1.20.1.jar" --nogui < "$W/vanilla/in" > server.out 2>&1 ) &
VPID=$!
$FIRNC -o "$W/mcsrv" demos/mcsrv/main.fi 2>"$W/err" || { echo "  FAIL  compile mcsrv"; head -5 "$W/err"; exit 1; }
for i in $(seq 1 120); do grep -q 'Done (' "$W/vanilla/server.out" 2>/dev/null && break; sleep 1; done
grep -q 'Done (' "$W/vanilla/server.out" || { echo "  FAIL  vanilla server did not start"; exit 1; }
node "$TOOLS/$BOT" 127.0.0.1 "$VPORT" > "$W/vanilla.json" 2>"$W/vbot.err"
# Started only now: its tick budget must not run out while the vanilla bot works.
"$W/mcsrv" --port "$FPORT" --mode 1 --ticks 48000 --ops RsBot:4 --biome "$BIOME" > "$W/f.out" 2>&1 &
FPID=$!
sleep 2
node "$TOOLS/$BOT" 127.0.0.1 "$FPORT" > "$W/firn.json" 2>"$W/fbot.err"
echo "vanilla:"; node "$TOOLS/${CHECK[0]}" "${CHECK[@]:1}" "$W/vanilla.json" || ERR=1
echo "firn vs vanilla:"; node "$TOOLS/${CHECK[0]}" "${CHECK[@]:1}" "$W/firn.json" "$W/vanilla.json" || ERR=1
echo "negative control (wrong expectation must fail):"
# The checker exits 1 here by design, so its output is judged rather than its status.
WRONG=$(node "$TOOLS/${CHECK[0]}" "${CHECK[@]:1}" "$W/firn.json" - wrong)
if grep -q "FAIL  $WRONG_KEY: .*expected " <<< "$WRONG"; then echo "  ok    wrong expectation detected"; else echo "  FAIL  wrong expectation not detected"; ERR=1; fi
if [ $ERR -eq 0 ]; then echo "RESULT mc-server-world $STAGE: ok"; else echo "RESULT mc-server-world $STAGE: FAIL"; fi
[ -n "${RS_KEEP:-}" ] && mkdir -p "$RS_KEEP" && cp "$W"/*.json "$W"/*.err "$W"/f.out "$RS_KEEP"/ 2>/dev/null
exit $ERR

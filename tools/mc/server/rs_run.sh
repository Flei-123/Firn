#!/usr/bin/env bash
# tools/mc/server/rs_run.sh [stage1|stage2|fluid|place|support|tick|grow|fire|flora|piston] -- block behaviour vs vanilla 1.20.1: creative bot builds circuits or pours fluids; block_change sequences and tick timing compared. stage1: lever/wire/lamp/repeater/torch; stage2: buttons/observer/comparator/redstone block; fluid: water and lava (spread, slopes, sources, waterlogging, hardening, draining); place: every block item set in several situations, final states compared (PLACE_FILTER=<item regex> narrows it).; support: the support of every block is taken away, states and drops compared; grow: saplings, mushrooms and fungi bone-mealed into trees; fire: spreading, burning out, soul fire, lava, flint and steel, rain; flora: chain plants, bamboo, amethyst, copper; piston: block action packets and entities carried by pistons.
set -uo pipefail
cd "$(dirname "$0")/../../.."
REPO=$(pwd)
. tools/testkit/firnc.sh
export FIRNLIB="$REPO/lib"
JARS=${MC_JARS:-/root/.w5/jars}
TOOLS="$REPO/tools/mc/server"
STAGE=${1:-stage1}
case "$STAGE" in piston) BOT=bot_piston.cjs; CHECK=check_piston.cjs ;; tick) BOT=bot_tick.cjs; CHECK=check_tick.cjs ;; grow) BOT=bot_grow.cjs; CHECK=check_grow.cjs ;; fire) BOT=bot_fire.cjs; CHECK=check_fire.cjs ;; flora) BOT=bot_flora.cjs; CHECK=check_flora.cjs ;; stage1) BOT=bot_rs.cjs; CHECK=check_rs.cjs ;; stage2) BOT=bot_rs2.cjs; CHECK=check_rs2.cjs ;;
fluid) BOT=bot_fluid.cjs; CHECK=check_fluid.cjs ;; place|support) BOT=bot_place.cjs; CHECK=check_place.cjs ;;
*) echo "usage: rs_run.sh [stage1|stage2|fluid|place|support|tick|grow|fire|flora|piston]"; exit 2 ;; esac
# The long stage walks far and must not be disturbed by random ticks.
VIEW=8; SIM=4; TICKS=3000; BOT_ARGS=""; RULES=""; FIRN_ARGS=""; RULES_BOT=RuleBot
case "$STAGE" in
tick)
  VIEW=8; SIM=8; TICKS=48000; FIRN_ARGS="--ops RsBot:4" ;;
grow|fire|flora|piston)
  VIEW=8; SIM=8; TICKS=48000; FIRN_ARGS="--ops RsBot:4" ;;
place|support)
  VIEW=10; SIM=10; TICKS=48000; BOT_ARGS=${PLACE_FILTER:-}; FIRN_ARGS="--ops $RULES_BOT:4"
  # Console commands for BOTH servers. The daylight detector reads the sun, so it stands still at noon.
  RULES="gamerule randomTickSpeed 0|gamerule doTileDrops false|gamerule doWeatherCycle false|gamerule doDaylightCycle false|time set noon" ;;
esac
if [ "$STAGE" = support ]; then export PLACE_CASES="$TOOLS/support_cases.cjs"; RULES=${RULES/gamerule doTileDrops false|/}; fi
W=$(mktemp -d)
VPID=""; FPID=""
cleanup() { exec 3>&- 2>/dev/null; for p in $VPID $FPID; do kill "$p" 2>/dev/null; done; sleep 1; for p in $VPID $FPID; do kill -9 "$p" 2>/dev/null; done; rm -rf "$W"; }
trap cleanup EXIT
# The trees come from the configured features of the user's jar.
if [ "$STAGE" = grow ]; then
  cp -r tools/mcgen/worldgen/1.20.1 "$W/data"
  bash tools/mc/wgen/extract_struct_data.sh "$JARS/server-1.20.1.jar" "$W/data" || { echo "  FAIL  extract data"; exit 1; }
  FIRN_ARGS="$FIRN_ARGS --worldgen $W/data"
fi
ERR=0
free_port() { python3 -I -c 'import socket;s=socket.socket();s.bind(("127.0.0.1",0));print(s.getsockname()[1])'; }
VPORT=$(free_port); FPORT=$(free_port)
mkdir -p "$W/vanilla"
cat > "$W/vanilla/server.properties" <<PROPS
online-mode=false
server-port=$VPORT
level-type=flat
view-distance=$VIEW
allow-flight=true
simulation-distance=$SIM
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
# The tick stage builds its scene itself and therefore needs an operator called RsBot on vanilla too.
case "$STAGE" in tick|grow|fire|flora|piston) python3 -I -c 'import hashlib,json,uuid
h=bytearray(hashlib.md5(b"OfflinePlayer:RsBot").digest());h[6]=h[6]&15|48;h[8]=h[8]&63|128
print(json.dumps([{"uuid":str(uuid.UUID(bytes=bytes(h))),"name":"RsBot","level":4}]))' > "$W/vanilla/ops.json" ;; esac
mkfifo "$W/vanilla/in"; exec 3<>"$W/vanilla/in"
( cd "$W/vanilla" && exec java -Xmx1G -jar "$JARS/server-1.20.1.jar" --nogui < "$W/vanilla/in" > server.out 2>&1 ) &
VPID=$!
$FIRNC -o "$W/mcsrv" demos/mcsrv/main.fi 2>"$W/err" || { echo "  FAIL  compile mcsrv"; head -5 "$W/err"; exit 1; }
for i in $(seq 1 120); do grep -q 'Done (' "$W/vanilla/server.out" 2>/dev/null && break; sleep 1; done
grep -q 'Done (' "$W/vanilla/server.out" || { echo "  FAIL  vanilla server did not start"; exit 1; }
sleep 2
# apply_rules <fd of a server console>
apply_rules() { local IFS='|' rule; for rule in $RULES; do echo "$rule" >&"$1"; done; }
apply_rules 3
node "$TOOLS/$BOT" 127.0.0.1 "$VPORT" $BOT_ARGS > "$W/vanilla.json" 2>"$W/vbot.err"
# Started only now: its tick budget must not run out while the vanilla bot works.
"$W/mcsrv" --port "$FPORT" --mode 1 --ticks "$TICKS" ${FIRN_ARGS} > "$W/f.out" 2>&1 &
FPID=$!
sleep 2
# The Firn server takes the same rules from an operator that only sets them and leaves again.
if [ -n "$RULES" ]; then
  echo "$RULES" | tr '|' '\n' > "$W/rules.txt"
  node "$TOOLS/cmd_bot.cjs" 127.0.0.1 "$FPORT" "$RULES_BOT" "$W/rules.txt" "$W/rules.json" 2>"$W/rbot.err" || { echo "  FAIL  set the rules on Firn"; head -5 "$W/rbot.err"; exit 1; }
fi
node "$TOOLS/$BOT" 127.0.0.1 "$FPORT" $BOT_ARGS > "$W/firn.json" 2>"$W/fbot.err"
echo "vanilla:"; node "$TOOLS/$CHECK" "$W/vanilla.json" || ERR=1
echo "firn vs vanilla:"; node "$TOOLS/$CHECK" "$W/firn.json" "$W/vanilla.json" || ERR=1
echo "negative control (wrong expectation must fail):"
if node "$TOOLS/$CHECK" "$W/firn.json" - wrong >/dev/null; then echo "  FAIL  wrong expectation not detected"; ERR=1; else echo "  ok    wrong expectation detected"; fi
# Both worlds are thrown away, so the servers are killed by the cleanup instead of saving them.
[ -n "${RS_KEEP:-}" ] && mkdir -p "$RS_KEEP" && cp "$W"/*.json "$W"/*.err "$W"/f.out "$W"/vanilla/server.out "$RS_KEEP"/ 2>/dev/null
exit $ERR

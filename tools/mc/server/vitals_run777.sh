#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0
# tools/mc/server/vitals_run777.sh -- protocol 777: hurting, hunger, eating, death and respawn, Firn server vs the vanilla 26.3 jar
# (bot777 runs the same script on both, check_vitals compares). VITALS_KEEP=<dir> keeps the recordings, VITALS_SRV=<binary> skips the build.
set -uo pipefail
cd "$(dirname "$0")/../../.."
TOOLS=$(pwd)/tools/mc/server
JAR=${JAR:-/root/.w5/jars/server-26.3.jar}
JAVA=${JAVA:-/root/tools/jdk25/bin/java}
. tools/testkit/firnc.sh
export FIRNLIB="$(pwd)/lib"
BREAD_ID=1067
HOTBAR=36
W=$(mktemp -d); PIDS=""
cleanup() { exec 3>&- 4>&- 2>/dev/null; for p in $PIDS; do kill "$p" 2>/dev/null; done; sleep 1; for p in $PIDS; do kill -9 "$p" 2>/dev/null; done; rm -rf "$W"; }
trap cleanup EXIT
fail() { echo "  FAIL  $1"; echo "RESULT vitals777: FAIL"; exit 1; }
free_port() { python3 -I -c 'import socket;s=socket.socket();s.bind(("127.0.0.1",0));print(s.getsockname()[1])'; }
OPS=$(python3 -I -c 'import hashlib,uuid,json
b=bytearray(hashlib.md5(b"OfflinePlayer:Bot").digest());b[6]=(b[6]&15)|0x30;b[8]=(b[8]&0x3f)|0x80
print(json.dumps([{"uuid":str(uuid.UUID(bytes=bytes(b))),"name":"Bot","level":4,"bypassesPlayerLimit":False}]))')
if [ -n "${VITALS_SRV:-}" ]; then
    cp "$VITALS_SRV" "$W/fmc"
else
    $FIRNC -o "$W/fmc" demos/firnmc-server/main.fi 2>"$W/err" || { head -10 "$W/err"; fail "firnmc-server does not compile"; }
fi
mkdir -p "$W/van" "$W/fir"
cp "$JAR" "$W/van/server.jar"; echo "eula=true" > "$W/van/eula.txt"; echo "$OPS" > "$W/van/ops.json"; echo "$OPS" > "$W/fir/ops.json"
VPORT=$(free_port); FPORT=$(free_port)
printf 'server-ip=127.0.0.1\nserver-port=%s\nonline-mode=false\ngamemode=creative\ndifficulty=easy\nlevel-type=minecraft\\:flat\ngenerate-structures=false\nview-distance=4\nspawn-protection=0\nwhite-list=false\nenforce-whitelist=false\nspawn-monsters=false\n' "$VPORT" > "$W/van/server.properties"
echo 'gamemode=creative' > "$W/fir/server.properties"
mkfifo "$W/vin" "$W/fin"; exec 3<>"$W/vin"; exec 4<>"$W/fin"
( cd "$W/van" && exec "$JAVA" -Xmx1G -jar server.jar nogui < "$W/vin" > "$W/van.log" 2>&1 ) & PIDS="$PIDS $!"
( cd "$W/fir" && exec "$W/fmc" nogui --protocol 777 --port "$FPORT" < "$W/fin" > "$W/fir.log" 2>&1 ) & PIDS="$PIDS $!"
for i in $(seq 1 180); do grep -aq 'Done (' "$W/van.log" 2>/dev/null && grep -aq 'Done (' "$W/fir.log" 2>/dev/null && break; sleep 1; done
grep -aq 'Done (' "$W/van.log" || fail "vanilla did not start"
grep -aq 'Done (' "$W/fir.log" || fail "firn did not start"
# 777 has no /gamerule yet, so regeneration stays on: hunger goes first, and below 18 food nothing heals the damage.
# The "data get" lines only answer on vanilla and are there to read in a kept recording.
# Players join in creative: a creative slot packet sent right after "/gamemode creative" can overtake the command on a loaded
# server and is then dropped, so there is no mode switch before "!give".
cat > "$W/script.txt" <<SCRIPT
!loaded
!give $HOTBAR $BREAD_ID
data get entity Bot Inventory
gamemode survival
!wait 5000
!mark hunger
effect give Bot minecraft:hunger 2 255
!wait 6000
!mark damage
damage Bot 7 minecraft:magic
!wait 2000
!mark eat
!use
!wait 2500
data get entity Bot foodLevel
!mark death
damage Bot 100 minecraft:magic
!wait 2000
!mark respawn
!respawn
!wait 3000
SCRIPT
node "$TOOLS/bot777.cjs" 127.0.0.1 "$VPORT" Bot "$W/script.txt" "$W/vanilla.json" 2>"$W/bv.err" &
B1=$!
node "$TOOLS/bot777.cjs" 127.0.0.1 "$FPORT" Bot "$W/script.txt" "$W/firn.json" 2>"$W/bf.err" &
B2=$!
wait $B1 $B2
[ -n "${VITALS_KEEP:-}" ] && mkdir -p "$VITALS_KEEP" && cp "$W"/*.json "$W"/*.err "$W"/*.log "$VITALS_KEEP"/ 2>/dev/null
ERR=0
echo "vanilla:"; node "$TOOLS/check_vitals.cjs" "$W/vanilla.json" || ERR=1
echo "firn vs vanilla:"; node "$TOOLS/check_vitals.cjs" "$W/firn.json" "$W/vanilla.json" || ERR=1
echo "negative control (skewed reference must fail):"
if node "$TOOLS/check_vitals.cjs" "$W/firn.json" "$W/vanilla.json" wrong >/dev/null; then echo "  FAIL  skew not detected"; ERR=1; else echo "  ok    skew detected"; fi
echo stop >&3
for i in $(seq 1 60); do kill -0 ${PIDS%% *} 2>/dev/null || break; sleep 1; done
[ $ERR -eq 0 ] && echo "RESULT vitals777: ok" || echo "RESULT vitals777: FAIL"
exit $ERR

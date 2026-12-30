#!/usr/bin/env bash
# tools/mc/wgen/village_server_gate.sh -- a village as the Firn server delivers it against the real 1.20.1 server with the same seed:
# block states, block entities and chest content of 5x5 chunks. Env: VILLAGE_SEED, VILLAGE_AT="cx cz", KEEP=<dir>
set -uo pipefail
cd "$(dirname "$0")/../../.."
ROOT=$(pwd)
FIRNC=${FIRNC:-$(bash tools/mc/firnc.sh)}
export FIRNLIB="$ROOT/lib"
JARS=${MC_JARS:-/root/.w5/jars}
SEED=${VILLAGE_SEED:-5}
export VILLAGE_AT=${VILLAGE_AT:-"-13 -29"}
W=$(mktemp -d)
VPID=""; FPID=""
cleanup() { exec 3>&- 2>/dev/null; for p in $VPID $FPID; do kill "$p" 2>/dev/null; done; sleep 1; for p in $VPID $FPID; do kill -9 "$p" 2>/dev/null; done; rm -rf "$W"; }
trap cleanup EXIT
ERR=0
free_port() { python3 -I -c 'import socket;s=socket.socket();s.bind(("127.0.0.1",0));print(s.getsockname()[1])'; }
VPORT=$(free_port)

$FIRNC -o "$W/firnmc-server" demos/firnmc-server/main.fi 2>"$W/err" || { echo "  FAIL  compile firnmc-server"; head -5 "$W/err"; exit 1; }
cp -r tools/mcgen/worldgen/1.20.1 "$W/data"
bash tools/mc/wgen/extract_struct_data.sh "$JARS/server-1.20.1.jar" "$W/data" || { echo "  FAIL  extract structure data"; exit 1; }

# properties <dir> <port> <level-type>. The watchdog is off: a loaded machine takes over a minute to generate the village.
properties() {
    mkdir -p "$1"
    printf 'online-mode=false\nserver-port=%s\nlevel-type=%s\nlevel-seed=%s\nlevel-name=gw\nview-distance=4\nsimulation-distance=3\nspawn-protection=0\nenforce-secure-profile=false\nwhite-list=false\nspawn-monsters=false\nspawn-animals=false\nspawn-npcs=false\ndifficulty=peaceful\ngamemode=creative\ngenerate-structures=true\nmax-tick-time=-1\n' "$2" "$3" "$SEED" >"$1/server.properties"
    python3 -I -c 'import hashlib,uuid,json
b=bytearray(hashlib.md5(b"OfflinePlayer:BoxBot").digest());b[6]=(b[6]&15)|0x30;b[8]=(b[8]&0x3f)|0x80
print(json.dumps([{"uuid":str(uuid.UUID(bytes=bytes(b))),"name":"BoxBot","level":4,"bypassesPlayerLimit":False}]))' >"$1/ops.json"
}

properties "$W/vanilla" "$VPORT" 'minecraft\:normal'
echo "eula=true" >"$W/vanilla/eula.txt"
mkfifo "$W/vanilla/in"; exec 3<>"$W/vanilla/in"
( cd "$W/vanilla" && exec java -Xmx2G -jar "$JARS/server-1.20.1.jar" --nogui <"$W/vanilla/in" >server.out 2>&1 ) &
VPID=$!
for _ in $(seq 1 400); do grep -aq 'Done (' "$W/vanilla/server.out" 2>/dev/null && break; sleep 1; done
grep -aq 'Done (' "$W/vanilla/server.out" || { echo "  FAIL  vanilla server did not start"; tail -5 "$W/vanilla/server.out"; exit 1; }
# Generating the area can stall vanilla long enough to drop the player; what it generated stays, so a new join gets further.
vanilla_dump() {
    for _ in 1 2 3; do
        node tools/mc/wgen/village_bot.cjs 127.0.0.1 "$VPORT" >"$W/vanilla.json" 2>"$W/vbot.err" && return 0
    done
    return 1
}
vanilla_dump || { echo "  FAIL  bot on vanilla"; head -20 "$W/vbot.err"; grep -av ' INFO\]: Preparing' "$W/vanilla/server.out" | tail -8; exit 1; }
echo stop >&3
wait "$VPID" 2>/dev/null; VPID=""

# firn <run> <data dir> -> $W/<run>.json
firn() {
    local port
    port=$(free_port)
    properties "$W/$1" "$port" 'minecraft\:normal'
    echo "worldgen-data=$2" >>"$W/$1/server.properties"
    ( cd "$W/$1" && exec "$W/firnmc-server" nogui </dev/null >server.out 2>&1 ) &
    FPID=$!
    for _ in $(seq 1 100); do grep -aq 'Done (' "$W/$1/server.out" 2>/dev/null && break; sleep 0.2; done
    grep -aq 'Done (' "$W/$1/server.out" || { echo "  FAIL  firn server start"; tail -5 "$W/$1/server.out"; exit 1; }
    node tools/mc/wgen/village_bot.cjs 127.0.0.1 "$port" >"$W/$1.json" 2>"$W/$1.bot.err" || { echo "  FAIL  bot on firn"; head -5 "$W/$1.bot.err"; tail -5 "$W/$1/server.out"; exit 1; }
    kill "$FPID" 2>/dev/null; wait "$FPID" 2>/dev/null; FPID=""
}

firn firn "$W/data"
echo "firn vs vanilla:"
node tools/mc/wgen/check_village.cjs "$W/firn.json" "$W/vanilla.json" || ERR=1
grep -a 'worldgen:' "$W/firn/server.out" | sort | uniq -c | head -5

# Negative control: without the village processors and with a single roll per chest the comparison must fail.
cp -r "$W/data" "$W/bad"
for f in "$W"/bad/processor_list/*.json; do echo '{"processors":[]}' >"$f"; done
sed -i 's/"rolls": {/"bonus_rolls": 0.0, "rolls": 1, "unused": {/' "$W"/bad/loot_tables/chests/village/*.json
firn skewed "$W/bad"
echo "negative control (skewed data must fail):"
node tools/mc/wgen/check_village.cjs "$W/skewed.json" "$W/vanilla.json" >"$W/bad.report"
if [ $? -eq 1 ]; then echo "  ok    skew detected:"; grep 'differences:' "$W/bad.report"; else echo "  FAIL  skew not detected"; ERR=1; fi
[ -n "${KEEP:-}" ] && mkdir -p "$KEEP" && cp "$W"/*.json "$W"/*.err "$W"/firn/server.out "$KEEP"/ 2>/dev/null
[ $ERR = 0 ] && echo "RESULT mc-village-server: ok" || echo "RESULT mc-village-server: FAIL"
exit $ERR

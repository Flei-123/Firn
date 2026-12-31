#!/usr/bin/env bash
# tools/mc/wgen/village_server_gate.sh -- a village as the Firn server delivers it, 5x5 chunks: block entities and chest content
# against the real 1.20.1 server with the same seed, every block state against the vanilla generator (WgStructureBlockOracle).
# Env: VILLAGE_SEED, VILLAGE_AT="cx cz", KEEP=<dir>
set -uo pipefail
cd "$(dirname "$0")/../../.."
FIRNC=${FIRNC:-$(bash tools/mc/firnc.sh)}
. tools/mc/wgen/struct_env.sh
SEED=${VILLAGE_SEED:-5}
export VILLAGE_AT=${VILLAGE_AT:-"-13 -29"}
VPID=""; FPID=""
cleanup() { exec 3>&- 2>/dev/null; for p in $VPID $FPID; do kill "$p" 2>/dev/null; done; sleep 1; for p in $VPID $FPID; do kill -9 "$p" 2>/dev/null; done; rm -rf "$W"; }
trap cleanup EXIT
ERR=0
free_port() { python3 -I -c 'import socket;s=socket.socket();s.bind(("127.0.0.1",0));print(s.getsockname()[1])'; }
VPORT=$(free_port)

$FIRNC -o "$W/firnmc-server" demos/firnmc-server/main.fi 2>"$W/err" || { echo "  FAIL  compile firnmc-server"; head -5 "$W/err"; exit 1; }
struct_probe village_probe
struct_data
struct_oracle WgStructureBlockOracle WgTemplateEntities WgSurfaceOracle WgCarve WgFeatures WgVanilla
# The same 5x5 chunks village_bot.cjs compares.
read -r CX CZ <<<"$VILLAGE_AT"
TARGETS=""
for x in $(seq $((CX - 2)) $((CX + 2))); do for z in $(seq $((CZ - 2)) $((CZ + 2))); do TARGETS="$TARGETS $SEED:$x:$z"; done; done
"$W/village_probe" "$W/data" full $TARGETS >"$W/probe.txt" || { echo "  FAIL  village_probe"; head -5 "$W/probe.txt"; exit 1; }

# blocks_match <client json> <report>: the delivered block states against the vanilla generator.
blocks_match() {
    node tools/mc/wgen/village_dump.cjs "$1" "$W/probe.txt" >"$1.dump" || { echo "  FAIL  dump of $1"; exit 1; }
    oracle_blocks "$1.dump" full >"$2"
}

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
    for _ in $(seq 1 600); do grep -aq 'Done (' "$W/$1/server.out" 2>/dev/null && break; sleep 0.5; done
    grep -aq 'Done (' "$W/$1/server.out" || { echo "  FAIL  firn server start"; tail -5 "$W/$1/server.out"; exit 1; }
    node tools/mc/wgen/village_bot.cjs 127.0.0.1 "$port" >"$W/$1.json" 2>"$W/$1.bot.err" || { echo "  FAIL  bot on firn"; head -5 "$W/$1.bot.err"; tail -5 "$W/$1/server.out"; exit 1; }
    kill "$FPID" 2>/dev/null; wait "$FPID" 2>/dev/null; FPID=""
}

firn firn "$W/data"
echo "firn vs vanilla:"
node tools/mc/wgen/check_village.cjs "$W/firn.json" "$W/vanilla.json" || ERR=1
if blocks_match "$W/firn.json" "$W/oracle.txt"; then
    grep '^chunks \|]: chunks ' "$W/oracle.txt" | sed 's/.*chunks /  ok    delivered blocks = vanilla generator: chunks /'
else
    echo "  FAIL  delivered blocks differ from the vanilla generator"; grep -E 'Exception|KIND |chunks ' "$W/oracle.txt" | head -12 | cut -c1-200; ERR=1
fi
grep -a 'worldgen:' "$W/firn/server.out" | sort | uniq -c | head -5

# Negative control: without the village processors and with a single roll per chest the comparison must fail.
cp -r "$W/data" "$W/bad"
for f in "$W"/bad/processor_list/*.json; do echo '{"processors":[]}' >"$f"; done
sed -i 's/"rolls": {/"bonus_rolls": 0.0, "rolls": 1, "unused": {/' "$W"/bad/loot_tables/chests/village/*.json
firn skewed "$W/bad"
echo "negative control (skewed data must fail):"
node tools/mc/wgen/check_village.cjs "$W/skewed.json" "$W/vanilla.json" >"$W/bad.report"
if [ $? -eq 1 ]; then echo "  ok    chest skew detected:"; grep 'differences:' "$W/bad.report"; else echo "  FAIL  chest skew not detected"; ERR=1; fi
# Red only counts with reported differences: a crashing oracle is not a detected change.
if ! blocks_match "$W/skewed.json" "$W/bad_oracle.txt" && grep -q 'WRONG ' "$W/bad_oracle.txt"; then
    echo "  ok    block skew detected ($(grep -c 'WRONG ' "$W/bad_oracle.txt") reported differences)"
else
    echo "  FAIL  block skew not detected"; ERR=1
fi
[ -n "${KEEP:-}" ] && mkdir -p "$KEEP" && cp "$W"/*.json "$W"/*.err "$W"/*.txt "$W"/firn/server.out "$KEEP"/ 2>/dev/null
[ $ERR = 0 ] && echo "RESULT mc-village-server: ok" || echo "RESULT mc-village-server: FAIL"
exit $ERR

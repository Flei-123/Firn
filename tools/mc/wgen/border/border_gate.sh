#!/usr/bin/env bash
# Chunk post-processing: the same chunks from vanilla 1.20.1 and from firnmc-server (same seed), block state by block state.
# The negative control is the same server built without the post-processing call.
# Env: BORDER_SEED, BORDER_TARGETS="cx:cz ...", BORDER_RADIUS, KEEP=<dir> keeps dumps and logs.
set -uo pipefail
cd "$(dirname "$0")/../../../.."
. tools/mc/wgen/struct_env.sh
SEED=${BORDER_SEED:-5}
TARGETS=${BORDER_TARGETS:-"-17:-4 -13:-89"}
RADIUS=${BORDER_RADIUS:-3}
PIDS=""
cleanup() {
    exec 3>&- 4>&- 2>/dev/null
    for p in $PIDS; do kill "$p" 2>/dev/null; done
    sleep 2
    for p in $PIDS; do kill -9 "$p" 2>/dev/null; done
    rm -rf "$W"
}
trap cleanup EXIT
free_port() { python3 -I -c 'import socket;s=socket.socket();s.bind(("127.0.0.1",0));print(s.getsockname()[1])'; }
VPORT=$(free_port); FPORT=$(free_port)
struct_data
mkdir -p "$W/vanilla" "$W/firn"
python3 -I -c 'import hashlib,uuid,json
b=bytearray(hashlib.md5(b"OfflinePlayer:BorderBot").digest());b[6]=(b[6]&15)|0x30;b[8]=(b[8]&0x3f)|0x80
print(json.dumps([{"uuid":str(uuid.UUID(bytes=bytes(b))),"name":"BorderBot","level":4,"bypassesPlayerLimit":False}]))' > "$W/vanilla/ops.json"
cp "$W/vanilla/ops.json" "$W/firn/ops.json"
common="online-mode=false
level-seed=$SEED
view-distance=$((RADIUS + 2))
simulation-distance=5
spawn-protection=0
enforce-secure-profile=false
white-list=false
spawn-monsters=false
spawn-animals=false
spawn-npcs=false
difficulty=peaceful
gamemode=creative
generate-structures=true"
printf '%s\nserver-port=%s\nmax-tick-time=-1\n' "$common" "$VPORT" > "$W/vanilla/server.properties"
printf '%s\nserver-port=%s\nlevel-type=minecraft:normal\nlevel-name=gw\nworldgen-data=%s\n' "$common" "$FPORT" "$W/data" > "$W/firn/server.properties"
echo "eula=true" > "$W/vanilla/eula.txt"
build() { "$FIRNC" --opt-level=release-fast -o "$1" demos/firnmc-server/main.fi 2>"$W/err" || { echo "  FAIL  compile firnmc-server"; head -8 "$W/err"; exit 1; }; }
build "$W/firnmc-server"
mkdir -p "$W/raw"
cp -r lib "$W/raw/lib"
sed -i '/postprocess\.postprocess_chunk/d' "$W/raw/lib/mc/server/ent/ent_worldgen.fi"
FIRNLIB="$W/raw/lib" build "$W/firnmc-raw"
mkfifo "$W/vanilla/in" "$W/firn/in"; exec 3<>"$W/vanilla/in" 4<>"$W/firn/in"
( cd "$W/vanilla" && exec "$JDK25/bin/java" -Xmx2G -jar "$JARS/server-1.20.1.jar" --nogui < in > server.out 2>&1 ) &
PIDS="$!"
for _ in $(seq 1 240); do grep -aq 'Done (' "$W/vanilla/server.out" 2>/dev/null && break; sleep 1; done
grep -aq 'Done (' "$W/vanilla/server.out" || { echo "  FAIL  vanilla server did not start"; tail -5 "$W/vanilla/server.out"; exit 1; }
node tools/mc/wgen/border/border_bot.cjs 127.0.0.1 "$VPORT" "$W/vanilla.bin" "$RADIUS" $TARGETS || { echo "  FAIL  vanilla bot"; exit 1; }
# dump_firn <binary> <name>: a fresh world each time, so nothing post-processed is kept from an earlier run
dump_firn() {
    rm -rf "$W/firn/gw"
    exec 4<>"$W/firn/in"
    ( cd "$W/firn" && exec "$1" nogui --protocol 763 < in > "$W/$2.out" 2>&1 ) &
    local pid=$!
    PIDS="$PIDS $pid"
    for _ in $(seq 1 600); do grep -aq 'Done (' "$W/$2.out" 2>/dev/null && break; sleep 0.2; done
    node tools/mc/wgen/border/border_bot.cjs 127.0.0.1 "$FPORT" "$W/$2.bin" "$RADIUS" $TARGETS || { echo "  FAIL  $2 bot"; tail -5 "$W/$2.out"; exit 1; }
    kill "$pid"; wait "$pid" 2>/dev/null
}
dump_firn "$W/firnmc-server" firn
dump_firn "$W/firnmc-raw" raw
[ -z "${KEEP:-}" ] || cp "$W/vanilla.bin" "$W/firn.bin" "$W/raw.bin" "$KEEP"/
[ -z "${BORDER_LINES:-}" ] || node tools/mc/wgen/border/border_diff.cjs "$W/vanilla.bin" "$W/firn.bin" "$BORDER_LINES"
node tools/mc/wgen/border/border_check.cjs "$W/vanilla.bin" "$W/firn.bin" "$W/raw.bin"

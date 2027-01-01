#!/usr/bin/env bash
# tools/mc/wgen/dungeon_server_gate.sh -- dungeon and fortress spawners and trail ruins as the Firn server delivers them to
# a client: the dungeon in a world without structures, the others in worlds with them.
set -uo pipefail
cd "$(dirname "$0")/../../.."
. tools/testkit/firnc.sh
. tools/mc/wgen/struct_env.sh
SPID=""
cleanup() { [ -z "$SPID" ] || kill -9 "$SPID" 2>/dev/null; rm -rf "$W"; }
trap cleanup EXIT
ERR=0

"$FIRNC" -o "$W/firnmc-server" demos/firnmc-server/main.fi 2>"$W/err" || { echo "  FAIL  compile firnmc-server"; head -5 "$W/err"; exit 1; }
struct_data

# start <dir> <seed> <generate-structures>: a server in its own world; sets PORT.
start() {
    PORT=$(python3 -I -c 'import socket;s=socket.socket();s.bind(("127.0.0.1",0));print(s.getsockname()[1])')
    mkdir -p "$W/$1"
    printf 'online-mode=false\nserver-port=%s\nlevel-type=minecraft\\:normal\nlevel-seed=%s\nlevel-name=gw\nview-distance=2\nsimulation-distance=2\nspawn-protection=0\nenforce-secure-profile=false\nwhite-list=false\ndifficulty=normal\ngamemode=creative\ngenerate-structures=%s\nmax-tick-time=-1\nworldgen-data=%s\n' "$PORT" "$2" "$3" "$W/data" >"$W/$1/server.properties"
    python3 -I -c 'import hashlib,uuid,json
b=bytearray(hashlib.md5(b"OfflinePlayer:BoxBot").digest());b[6]=(b[6]&15)|0x30;b[8]=(b[8]&0x3f)|0x80
print(json.dumps([{"uuid":str(uuid.UUID(bytes=bytes(b))),"name":"BoxBot","level":4,"bypassesPlayerLimit":False}]))' >"$W/$1/ops.json"
    ( cd "$W/$1" && exec "$W/firnmc-server" nogui </dev/null >server.out 2>&1 ) &
    SPID=$!
    for _ in $(seq 1 600); do grep -aq 'Done (' "$W/$1/server.out" 2>/dev/null && return 0; sleep 0.5; done
    echo "  FAIL  server start"; tail -5 "$W/$1/server.out"; exit 1
}

# check <label> <seed> <structures> <dimension> <x> <y> <z> <expected json>
check() {
    start "$1" "$2" "$3"
    local got
    local wait=90
    case $8 in *'"spawned":true'*) ;; *) wait=0 ;; esac
    got=$(SPAWN_WAIT_SECONDS=$wait node tools/mc/wgen/dungeon_bot.cjs 127.0.0.1 "$PORT" "$4" "$5" "$6" "$7" 2>"$W/$1/bot.err")
    kill "$SPID" 2>/dev/null; wait "$SPID" 2>/dev/null; SPID=""
    if [ "$got" = "$8" ]; then echo "  ok    $1: $got"; else echo "  FAIL  $1: got '$got', expected '$8'"; head -5 "$W/$1/bot.err"; ERR=1; fi
}

DUNGEON='{"block":"spawner","mob":"zombie","spawned":true}'
check dungeon-without-structures 42 false overworld 793 57 -736 "$DUNGEON"
# The server simulates no blaze yet, so only the spawner itself is checked here.
check fortress-spawner 5 true the_nether -225 76 -293 '{"block":"spawner","mob":"blaze","spawned":false}'
check trail-ruins 5 true overworld 237 52 -749 '{"block":"suspicious_gravel","mob":null,"spawned":false}'

# Negative control: another seed has no dungeon there.
start control 43 false
got=$(node tools/mc/wgen/dungeon_bot.cjs 127.0.0.1 "$PORT" overworld 793 57 -736 2>"$W/control/bot.err")
kill "$SPID" 2>/dev/null; wait "$SPID" 2>/dev/null; SPID=""
if [ -n "$got" ] && [ "$got" != "$DUNGEON" ]; then echo "  ok    negative control: $got"; else echo "  FAIL  negative control: '$got'"; ERR=1; fi

[ $ERR = 0 ] && echo "RESULT mc-dungeon-server: ok" || echo "RESULT mc-dungeon-server: FAIL"
exit $ERR

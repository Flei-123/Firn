# tools/mc/server/boss/boss_pair.sh -- sourced by the boss gates: vanilla 1.20.1 and firnmc-server with the same seed (so the End
#   is the same island on both), restartable on their own worlds.
#   BOSS_SRV=<binary> takes a built firnmc-server, BOSS_KEEP=<dir> keeps logs and recordings.
REPO=$(pwd)
. tools/testkit/firnc.sh
export FIRNLIB="$REPO/lib"
JARS=${MC_JARS:-/root/.w5/jars}
SEED=11
BOT_NAME=MobBot
W=$(mktemp -d)
VPID=""; FPID=""
boss_cleanup() {
    [ -n "${BOSS_KEEP:-}" ] && mkdir -p "$BOSS_KEEP" && cp "$W"/*.json "$W"/*.err "$W"/vanilla/server.out "$W"/firn/out.log "$BOSS_KEEP"/ 2>/dev/null
    exec 3>&- 4>&- 2>/dev/null
    for p in $VPID $FPID; do kill "$p" 2>/dev/null; done
    sleep 1
    for p in $VPID $FPID; do kill -9 "$p" 2>/dev/null; done
    rm -rf "$W"
}
trap boss_cleanup EXIT
free_port() { python3 -I -c 'import socket;s=socket.socket();s.bind(("127.0.0.1",0));print(s.getsockname()[1])'; }

boss_setup() {
    VPORT=$(free_port); FPORT=$(free_port)
    if [ -n "${BOSS_SRV:-}" ]; then
        cp "$BOSS_SRV" "$W/firnmc-server"
    else
        $FIRNC -o "$W/firnmc-server" demos/firnmc-server/main.fi 2>"$W/err" || { echo "  FAIL  compile firnmc-server"; head -8 "$W/err"; exit 1; }
    fi
    mkdir -p "$W/vanilla" "$W/firn"
    cat > "$W/vanilla/server.properties" <<PROPS
online-mode=false
server-port=$VPORT
level-type=flat
level-seed=$SEED
view-distance=8
simulation-distance=8
spawn-protection=0
enforce-secure-profile=false
generate-structures=false
gamemode=creative
difficulty=normal
allow-flight=true
PROPS
    echo "eula=true" > "$W/vanilla/eula.txt"
    printf 'level-type=minecraft:normal\nlevel-seed=%s\nlevel-name=gw\ngenerate-structures=false\nworldgen-data=%s/tools/mcgen/worldgen/1.20.1\nview-distance=8\nsimulation-distance=8\nwhite-list=false\nserver-port=%s\nonline-mode=false\ngamemode=creative\ndifficulty=normal\nallow-flight=true\n' "$SEED" "$REPO" "$FPORT" > "$W/firn/server.properties"
    python3 -I - "$W/firn/ops.json" "$BOT_NAME" <<'PY'
import hashlib, json, sys, uuid
b = bytearray(hashlib.md5(("OfflinePlayer:" + sys.argv[2]).encode()).digest())
b[6] = (b[6] & 0x0f) | 0x30
b[8] = (b[8] & 0x3f) | 0x80
json.dump([{"uuid": str(uuid.UUID(bytes=bytes(b))), "name": sys.argv[2], "level": 4, "bypassesPlayerLimit": False}], open(sys.argv[1], "w"))
PY
}

boss_start() {
    rm -f "$W/vanilla/in" "$W/firn/in"
    mkfifo "$W/vanilla/in" "$W/firn/in"
    exec 3<>"$W/vanilla/in" 4<>"$W/firn/in"
    ( cd "$W/vanilla" && exec java -Xmx1G -jar "$JARS/server-1.20.1.jar" --nogui < in > server.out 2>&1 ) &
    VPID=$!
    boss_run_firn
    for i in $(seq 1 180); do grep -q 'Done (' "$W/vanilla/server.out" 2>/dev/null && grep -q 'Done (' "$W/firn/out.log" 2>/dev/null && return; sleep 1; done
    echo "  FAIL  a server did not start"; tail -n 5 "$W/firn/out.log"; exit 1
}

boss_run_firn() {
    ( cd "$W/firn" && exec "$W/firnmc-server" nogui < in > out.log 2>&1 ) &
    FPID=$!
}

# Firn alone, for gates that watch our own client: console on fd 4.
boss_start_firn() {
    mkfifo "$W/firn/in"
    exec 4<>"$W/firn/in"
    boss_run_firn
    for i in $(seq 1 180); do grep -q 'Done (' "$W/firn/out.log" 2>/dev/null && return; sleep 1; done
    echo "  FAIL  firnmc-server did not start"; tail -n 5 "$W/firn/out.log"; exit 1
}

boss_stop() {
    echo stop >&3
    echo stop >&4
    for i in $(seq 1 60); do kill -0 "$VPID" 2>/dev/null || kill -0 "$FPID" 2>/dev/null || break; sleep 1; done
    kill -9 "$VPID" "$FPID" 2>/dev/null
}

# boss_bots <bot.cjs> <stage>: the same bot on both servers at once; leaves <stage>.vanilla.json and <stage>.firn.json in $W.
boss_bots() {
    local bot=$1 stage=$2
    node "$bot" 127.0.0.1 "$VPORT" "$stage" > "$W/$stage.vanilla.json" 2>"$W/$stage.vanilla.err" &
    local vbot=$!
    # Op only once the player is known, else vanilla ops a differently spelled offline id.
    for i in $(seq 1 360); do grep -q "$BOT_NAME joined" "$W/vanilla/server.out" && break; sleep 0.5; done
    echo "op $BOT_NAME" >&3
    node "$bot" 127.0.0.1 "$FPORT" "$stage" > "$W/$stage.firn.json" 2>"$W/$stage.firn.err"
    wait $vbot
}

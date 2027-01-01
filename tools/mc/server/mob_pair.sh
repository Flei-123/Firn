# tools/mc/server/mob_pair.sh -- sourced by the mob gates: one vanilla 1.20.1 server and one Firn server on a flat world, and a bot
#   run against both at once. pair_run <bot.cjs> <difficulty> [bot args] leaves vanilla.json and firn.json in $W.
#   MOB_KEEP=<dir> keeps the recordings, MOB_SRV=<binary> takes a built server.
REPO=$(pwd)
. tools/testkit/firnc.sh
export FIRNLIB="$REPO/lib"
JARS=${MC_JARS:-/root/.w5/jars}
TOOLS="$REPO/tools/mc/server"
W=$(mktemp -d)
VPID=""; FPID=""
pair_cleanup() {
    exec 3>&- 2>/dev/null
    for p in $VPID $FPID; do kill "$p" 2>/dev/null; done
    sleep 1
    for p in $VPID $FPID; do kill -9 "$p" 2>/dev/null; done
    rm -rf "$W"
}
trap pair_cleanup EXIT
free_port() { python3 -I -c 'import socket;s=socket.socket();s.bind(("127.0.0.1",0));print(s.getsockname()[1])'; }

pair_run() {
    local bot=$1 difficulty=$2
    shift 2
    local vport fport
    vport=$(free_port); fport=$(free_port)
    if [ -n "${MOB_SRV:-}" ]; then
        cp "$MOB_SRV" "$W/mcsrv"
    else
        $FIRNC -o "$W/mcsrv" demos/mcsrv/main.fi 2>"$W/err" || { echo "  FAIL  compile mcsrv"; head -5 "$W/err"; exit 1; }
    fi
    mkdir -p "$W/vanilla"
    cat > "$W/vanilla/server.properties" <<PROPS
online-mode=false
server-port=$vport
level-type=flat
view-distance=8
simulation-distance=8
spawn-protection=0
enforce-secure-profile=false
generate-structures=false
gamemode=creative
difficulty=$difficulty
PROPS
    echo "eula=true" > "$W/vanilla/eula.txt"
    mkfifo "$W/vanilla/in"; exec 3<>"$W/vanilla/in"
    ( cd "$W/vanilla" && exec java -Xmx1G -jar "$JARS/server-1.20.1.jar" --nogui < "$W/vanilla/in" > server.out 2>&1 ) &
    VPID=$!
    for i in $(seq 1 180); do grep -q 'Done (' "$W/vanilla/server.out" 2>/dev/null && break; sleep 1; done
    grep -q 'Done (' "$W/vanilla/server.out" || { echo "  FAIL  vanilla server did not start"; exit 1; }
    printf 'gamerule doMobSpawning false\nkill @e[type=!player]\n' >&3
    "$W/mcsrv" --port "$fport" --spawning 2 --mode 1 --ticks 40000 > "$W/f.out" 2>&1 &
    FPID=$!
    sleep 2
    node "$TOOLS/$bot" 127.0.0.1 "$vport" "$@" > "$W/vanilla.json" 2>"$W/vbot.err" &
    local vbot=$!
    # Op only once the player is known, else vanilla ops a differently spelled offline id.
    for i in $(seq 1 360); do grep -q 'MobBot joined' "$W/vanilla/server.out" && break; sleep 0.5; done
    echo "op MobBot" >&3
    node "$TOOLS/$bot" 127.0.0.1 "$fport" "$@" > "$W/firn.json" 2>"$W/fbot.err"
    wait $vbot
    [ -n "${MOB_KEEP:-}" ] && mkdir -p "$MOB_KEEP" && cp "$W"/*.json "$W"/*.err "$W"/f.out "$W"/vanilla/server.out "$MOB_KEEP"/ 2>/dev/null
    # A loaded vanilla server can hang in its shutdown; the exit trap kills it.
    echo stop >&3
    for i in $(seq 1 60); do kill -0 "$VPID" 2>/dev/null || break; sleep 1; done
}

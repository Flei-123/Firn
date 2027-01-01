# tools/mc/play/move_env.sh -- shared setup of the movement gates (sourced): temp dir, mcplay build, official 1.20.1 server with a
# console pipe, Xvfb, log waits. Env: FIRNC, KEEP_DIR (copy of logs and pictures), MCPLAY_BIN (skip the build).
. tools/testkit/firnc.sh
export FIRNLIB="$(pwd)/lib"
W=$(mktemp -d); SRV_PID=""; XV_PID=""; MC_PID=""; ERR=0
keep_logs() { [ -n "${KEEP_DIR:-}" ] && { mkdir -p "$KEEP_DIR"; cp "$W"/*.out "$W"/*.png "$W/server.log" "$KEEP_DIR"/ 2>/dev/null; }; }
cleanup() {
    keep_logs
    exec 3>&- 2>/dev/null
    [ -n "$MC_PID" ] && kill "$MC_PID" 2>/dev/null
    [ -n "$XV_PID" ] && kill "$XV_PID" 2>/dev/null
    [ -n "$SRV_PID" ] && kill "$SRV_PID" 2>/dev/null && sleep 2 && kill -9 "$SRV_PID" 2>/dev/null
    rm -rf "$W"
}
trap cleanup EXIT
fail() { echo "  FAIL  $1"; echo "RESULT $GATE: FAIL"; exit 1; }
bad() { echo "  FAIL  $1"; ERR=1; }

build_mcplay() {
    if [ -n "${MCPLAY_BIN:-}" ]; then cp "$MCPLAY_BIN" "$W/mcplay" || fail "MCPLAY_BIN"; return; fi
    $FIRNC -o "$W/mcplay" demos/mcplay/main.fi 2>"$W/err" || { head -10 "$W/err"; fail "demos/mcplay does not compile"; }
}

# start_server <gamemode> [extra server.properties line ...]
start_server() {
    mkdir -p "$W/srv"
    bash tools/mcclient/fetch_server.sh "$W/srv" 1.20.1 || fail "server download"
    echo "eula=true" > "$W/srv/eula.txt"
    PORT=$(python3 -c 'import socket;s=socket.socket();s.bind(("127.0.0.1",0));print(s.getsockname()[1])')
    printf '%s\n' server-ip=127.0.0.1 "server-port=$PORT" online-mode=false "gamemode=$1" force-gamemode=true level-seed=4242 \
        level-type=minecraft:flat generate-structures=false view-distance=5 simulation-distance=4 spawn-protection=0 difficulty=peaceful spawn-monsters=false \
        spawn-animals=false spawn-npcs=false enable-rcon=false enable-query=false > "$W/srv/server.properties"
    shift
    local line
    for line in "$@"; do echo "$line" >> "$W/srv/server.properties"; done
    mkfifo "$W/in"; exec 3<>"$W/in"
    ( cd "$W/srv" && exec "${JAVA:-/usr/bin/java}" -Xmx1G -Xms256M -jar server.jar nogui < "$W/in" > "$W/server.log" 2>&1 ) &
    SRV_PID=$!
    local i
    for i in $(seq 1 240); do grep -q 'Done (' "$W/server.log" 2>/dev/null && break; kill -0 "$SRV_PID" 2>/dev/null || break; sleep 1; done
    grep -q 'Done (' "$W/server.log" || { tail -10 "$W/server.log"; fail "server did not start"; }
    for line in "doDaylightCycle false" "doMobSpawning false" "doWeatherCycle false"; do say_server "gamerule $line"; done
    say_server "time set day"
}
say_server() { echo "$1" >&3; }

start_display() {
    local dn
    dn=$(bash tools/mc/pick_display.sh 90 100)
    Xvfb ":$dn" -screen 0 1024x600x24 >"$W/xvfb.log" 2>&1 & XV_PID=$!
    bash tools/mc/wait_display.sh "$dn"
    export DISPLAY=":$dn"
}

# wait_file <file> <pattern> <seconds>
wait_file() { local i; for i in $(seq 1 "$3"); do grep -qE "$2" "$1" 2>/dev/null && return 0; sleep 1; done; return 1; }

# start_client <name> <seconds> [VAR=value ...]; output in $W/run.out
start_client() {
    PN=$1
    local secs=$2
    shift 2
    env FIRN_AUDIO=null MCPLAY_AUDIO=0 MCPLAY_POS_LOG=1 MCPLAY_RUN_S="$secs" MCPLAY_FPS=30 MCPLAY_W=640 MCPLAY_H=360 MCPLAY_VIEW=3 "$@" \
        "$W/mcplay" 127.0.0.1 "$PORT" "$PN" > "$W/run.out" 2>&1 &
    MC_PID=$!
    wait_file "$W/server.log" "$PN joined the game" 120 || fail "no join"
}

# shot <name>: the client window (top left 640x360 of the root) as $W/<name>.png
shot() { xwd -root -silent -out "$W/$1.xwd" && python3 -I tools/mc/play/xwd_png.py "$W/$1.xwd" "$W/$1.png" 640 360 && rm -f "$W/$1.xwd"; }

finish() {
    if grep -qE "moved too quickly|moved wrongly" "$W/server.log"; then
        bad "server complains about movement: $(grep -E 'moved too quickly|moved wrongly' "$W/server.log" | head -1)"
    fi
    [ $ERR -eq 0 ] && echo "RESULT $GATE: ok" || echo "RESULT $GATE: FAIL"
    exit $ERR
}

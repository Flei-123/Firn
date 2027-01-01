#!/usr/bin/env bash
# tools/mc/play/world_env.sh -- shared by the gates of the world picture (particles, block entities, entities): a flat 1.20.1
# server, Xvfb, one mcplay client, server commands over fd 3, screenshots. Source it, then call world_up.
# Env: FIRNC, JAVA, MC_VIEW, MCPLAY_KEEP_DIR, WORLD_BIN (use a built client instead of building one), WORLD_PROPS (extra
# server.properties lines).
cd "$(dirname "${BASH_SOURCE[0]}")/../../.."
. tools/testkit/firnc.sh
export FIRNLIB="$(pwd)/lib" MCPLAY_PROTOCOL=763
JAVA=${JAVA:-/usr/bin/java}
W=$(mktemp -d); SRV_PID=""; XV_PID=""; PP=""; ERR=0

world_cleanup() {
    exec 3>&- 2>/dev/null
    if [ -n "${MCPLAY_KEEP_DIR:-}" ]; then mkdir -p "$MCPLAY_KEEP_DIR"; cp "$W"/*.out "$W"/*.png "$W"/server.log "$MCPLAY_KEEP_DIR"/ 2>/dev/null; fi
    [ -n "$PP" ] && kill "$PP" 2>/dev/null
    [ -n "$XV_PID" ] && kill "$XV_PID" 2>/dev/null
    [ -n "$SRV_PID" ] && kill "$SRV_PID" 2>/dev/null
    sleep 1; rm -rf "$W"
}
trap world_cleanup EXIT

die() { echo "  FAIL  $1"; echo "RESULT $GATE: FAIL"; exit 1; }
bad() { echo "  FAIL  $1"; ERR=1; }
cmd() { echo "$1" >&3; }
# wait_for <pattern> <seconds>: a line of the client log
wait_for() {
    local i
    for i in $(seq 1 $(($2 * 5))); do grep -Eq "$1" "$W/a.out" 2>/dev/null && return 0; kill -0 "$PP" 2>/dev/null || return 1; sleep 0.2; done
    return 1
}
shot() { xwd -root -silent -out "$W/$1.xwd" && python3 -I tools/mc/play/xwd2png.py "$W/$1.xwd" "$W/$1.png" 640 360; }
# count <png> <python expression over r, g, b>
count() { python3 -I -W ignore::DeprecationWarning -c 'import sys; from PIL import Image; f = eval("lambda r, g, b: " + sys.argv[2]); print(sum(1 for p in Image.open(sys.argv[1]).convert("RGB").getdata() if f(*p)))' "$W/$1.png" "$2"; }

world_up() {
    for t in Xvfb xwd; do command -v $t >/dev/null || die "missing tool: $t"; done
    if [ -n "${WORLD_BIN:-}" ]; then cp "$WORLD_BIN" "$W/mcplay"
    else $FIRNC --opt-level=dev-fast -o "$W/mcplay" demos/mcplay/main.fi 2>"$W/err" || { head -10 "$W/err"; die "demos/mcplay does not compile"; }; fi
    export MCCLIENT_JAR_CACHE=${MCCLIENT_JAR_CACHE:-/root/.w5/jars}
    export MC_VANILLA_JAR=${MC_VANILLA_JAR:-$MCCLIENT_JAR_CACHE/client-1.20.1.jar} MC_VANILLA_CACHE=${MC_VANILLA_CACHE:-$W/vanilla}
    mkdir -p "$W/srv"
    bash tools/mcclient/fetch_server.sh "$W/srv" 1.20.1 >/dev/null || die "server download"
    echo "eula=true" > "$W/srv/eula.txt"
    PORT=$(python3 -I -c 'import socket;s=socket.socket();s.bind(("127.0.0.1",0));print(s.getsockname()[1])')
    printf '%s\n' server-ip=127.0.0.1 "server-port=$PORT" online-mode=false gamemode=creative force-gamemode=true level-seed=4242 'level-type=minecraft\:flat' generate-structures=false \
        "view-distance=${MC_VIEW:-3}" "simulation-distance=${MC_VIEW:-3}" spawn-protection=0 difficulty=peaceful spawn-monsters=false spawn-animals=false spawn-npcs=false > "$W/srv/server.properties"
    # later keys win: a gate that summons animals or villagers must allow them
    [ -n "${WORLD_PROPS:-}" ] && printf '%s\n' $WORLD_PROPS >> "$W/srv/server.properties"
    mkfifo "$W/in"; exec 3<>"$W/in"
    ( cd "$W/srv" && exec "$JAVA" -Xmx1G -Xms256M -jar server.jar nogui < "$W/in" > "$W/server.log" 2>&1 ) & SRV_PID=$!
    for i in $(seq 1 180); do grep -q 'Done (' "$W/server.log" 2>/dev/null && break; kill -0 "$SRV_PID" 2>/dev/null || break; sleep 1; done
    grep -q 'Done (' "$W/server.log" || { tail -10 "$W/server.log"; die "server did not start"; }
    for gr in "doDaylightCycle false" "doMobSpawning false" "doWeatherCycle false" "sendCommandFeedback false"; do cmd "gamerule $gr"; done
    cmd "time set day"
    DN=$(bash tools/mc/pick_display.sh 120 70)
    Xvfb :$DN -screen 0 1024x600x24 >"$W/xvfb.log" 2>&1 & XV_PID=$!
    bash tools/mc/wait_display.sh $DN
    export DISPLAY=:$DN
}

# client_up <seconds>: starts the client and stands it at 0.5 -60 0.5 looking south
client_up() {
    MCPLAY_RUN_S=$1 MCPLAY_VIEW=${MC_VIEW:-3} MCPLAY_FPS=30 MCPLAY_W=640 MCPLAY_H=360 timeout $(($1 + 40)) "$W/mcplay" 127.0.0.1 "$PORT" WorldA > "$W/a.out" 2>&1 & PP=$!
    local i
    for i in $(seq 1 90); do grep -q "WorldA joined the game" "$W/server.log" 2>/dev/null && break; sleep 1; done
    sleep 3
    cmd "tp WorldA 0.5 -60 0.5 0 10"
    sleep 2
    world_shown
}

# A loaded host takes long for the first meshes: wait until the grass of the flat world is on the screen.
world_shown() {
    local i
    for i in $(seq 1 30); do
        shot ground && [ "$(count ground 'g > r and g > b and b < 120')" -gt 20000 ] && return 0
        sleep 1
    done
    die "the world never appeared on the screen"
}

# session_shot <name> <env assignments...>: one whole client session (join, `scene` of the gate, screenshot <name>.png, log
# <name>.out). The gate defines scene(); used to compare the same view across back ends or switches.
session_shot() {
    local name=$1; shift
    local joins i
    joins=$(grep -c "WorldA joined the game" "$W/server.log")
    env "$@" MCPLAY_RUN_S=60 MCPLAY_VIEW=${MC_VIEW:-3} MCPLAY_FPS=30 MCPLAY_W=640 MCPLAY_H=360 "$W/mcplay" 127.0.0.1 "$PORT" WorldA > "$W/a.out" 2>&1 & PP=$!
    for i in $(seq 1 90); do [ "$(grep -c 'WorldA joined the game' "$W/server.log")" -gt "$joins" ] && break; sleep 1; done
    sleep 3
    cmd "tp WorldA 0.5 -60 0.5 0 10"
    sleep 2
    world_shown
    scene
    sleep 5
    shot "$name"
    cp "$W/a.out" "$W/$name.out"
    kill "$PP" 2>/dev/null; wait "$PP" 2>/dev/null; PP=""
    sleep 1
}

finish() {
    cmd stop
    [ $ERR -eq 0 ] && echo "RESULT $GATE: ok" || echo "RESULT $GATE: FAIL"
    exit $ERR
}

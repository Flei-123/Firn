# tools/mc/play/screen_env.sh -- shared by the run_screen_*.sh gates (source it): official 1.20.1 flat server with a command pipe,
# Xvfb, one mcplay window driven by xdotool, screenshots and server side checks. Env: FIRNC, JAVA, MCPLAY_BIN (skip the build),
# MCPLAY_KEEP_DIR, SCREEN_SEED (same biome edges in every run), SCREEN_NEG=1 (negative control: the script leaves out the deciding input, the gate has to FAIL).
cd "$(dirname "${BASH_SOURCE[0]}")/../../.."
. tools/testkit/firnc.sh
export FIRNLIB="$(pwd)/lib"
JAVA=${JAVA:-/usr/bin/java}
export MC_VANILLA_JAR=${MC_VANILLA_JAR:-/root/.w5/jars/client-1.20.1.jar}
[ -f "$MC_VANILLA_JAR" ] || { echo "  FAIL  missing $MC_VANILLA_JAR"; exit 1; }
NAME=Screener
WIN_W=854; WIN_H=480; GUI_S=2
ERR=0
W=$(mktemp -d); SRV_PID=""; XV_PID=""; CL_PID=""
# settings a gate saves (F3+P, options screens) must never reach the real user's configuration
export MCPLAY_CONFIG="$W/mcplay.cfg"
cleanup() {
    if [ -n "${MCPLAY_KEEP_DIR:-}" ]; then mkdir -p "$MCPLAY_KEEP_DIR"; cp "$W"/*.out "$W"/*.png "$W"/server.log "$MCPLAY_KEEP_DIR"/ 2>/dev/null; fi
    exec 3>&- 2>/dev/null
    for p in "$CL_PID" "$XV_PID" "$SRV_PID"; do [ -n "$p" ] && kill "$p" 2>/dev/null; done
    sleep 1; rm -rf "$W"
}
trap cleanup EXIT
fail() { echo "  FAIL  $1"; echo "RESULT $GATE: FAIL"; exit 1; }
bad() { echo "  FAIL  $1"; ERR=1; }
ok() { echo "  ok    $1"; }

cmd() { echo "$1" >&3; sleep 0.3; }
# wait_log FILE PATTERN [seconds]
wait_log() { local i; for i in $(seq 1 $(( ${3:-20} * 5 ))); do grep -q "$2" "$1" 2>/dev/null && return 0; sleep 0.2; done; return 1; }

start_server() {
    mkdir -p "$W/srv"
    MCCLIENT_JAR_CACHE=${MCCLIENT_JAR_CACHE:-/root/.w5/jars} bash tools/mcclient/fetch_server.sh "$W/srv" 1.20.1 >/dev/null || fail "server download"
    echo "eula=true" > "$W/srv/eula.txt"
    PORT=$(python3 -I -c 'import socket;s=socket.socket();s.bind(("127.0.0.1",0));print(s.getsockname()[1])')
    printf '%s\n' server-ip=127.0.0.1 server-port=$PORT online-mode=false gamemode=survival force-gamemode=true level-type=minecraft:flat generate-structures=false \
        view-distance=3 simulation-distance=3 spawn-protection=0 difficulty=peaceful spawn-monsters=false spawn-animals=false \
        spawn-npcs=false sync-chunk-writes=false enable-command-block=true ${SCREEN_SEED:+level-seed=$SCREEN_SEED} > "$W/srv/server.properties"
    mkfifo "$W/in"; exec 3<>"$W/in"
    ( cd "$W/srv" && exec "$JAVA" -Xmx1G -Xms256M -jar server.jar nogui < "$W/in" > "$W/server.log" 2>&1 ) &
    SRV_PID=$!
    wait_log "$W/server.log" 'Done (' 300 || { tail -10 "$W/server.log"; fail "server did not start"; }
    cmd "gamerule doDaylightCycle false"; cmd "gamerule doMobSpawning false"; cmd "time set day"
}

start_client() {
    local bin=${MCPLAY_BIN:-}
    if [ -z "$bin" ]; then
        bin="$W/mcplay"
        $FIRNC --opt-level=dev-fast -o "$bin" demos/mcplay/main.fi 2>"$W/err" || { head -10 "$W/err"; fail "demos/mcplay does not compile"; }
    fi
    local dn; dn=$(bash tools/mc/pick_display.sh 120 70)
    Xvfb :$dn -screen 0 1024x600x24 >"$W/xvfb.log" 2>&1 & XV_PID=$!
    bash tools/mc/wait_display.sh $dn
    export DISPLAY=:$dn
    MCPLAY_AUDIO=${MCPLAY_AUDIO_OVERRIDE:-0} MCPLAY_CREATIVE=${SCREEN_CREATIVE:-0} MCPLAY_CONT_LOG=1 MCPLAY_RUN_S=${SCREEN_RUN_S:-600} MCPLAY_VIEW=3 MCPLAY_FPS=30 MCPLAY_W=$WIN_W MCPLAY_H=$WIN_H \
        MCPLAY_PROTOCOL=763 MCCLIENT_JAR_CACHE=${MCCLIENT_JAR_CACHE:-/root/.w5/jars} "$bin" 127.0.0.1 "$PORT" "$NAME" > "$W/client.out" 2>&1 &
    CL_PID=$!
    wait_log "$W/server.log" "$NAME joined the game" 90 || { tail -15 "$W/client.out"; fail "client did not join"; }
    # a loaded machine needs longer than the usual few seconds until the window is there
    local i
    for i in $(seq 1 60); do
        sleep 1
        WIN=$(xdotool search --name . 2>/dev/null | tail -1)
        [ -n "$WIN" ] && [ "$i" -ge 6 ] && break
    done
    [ -n "$WIN" ] || fail "no client window"
}

key() { xdotool key "$1"; sleep 0.4; }
click_at() { xdotool mousemove --window "$WIN" "$1" "$2"; sleep 0.2; xdotool mousedown ${3:-1}; sleep 0.2; xdotool mouseup ${3:-1}; sleep 0.5; }
# gui_click PANEL_W PANEL_H X Y [button]: click at GUI coordinates of a centred panel
gui_click() { click_at $(( (WIN_W - $1 * GUI_S) / 2 + $3 * GUI_S )) $(( (WIN_H - $2 * GUI_S) / 2 + $4 * GUI_S )) ${5:-1}; }
# capture the mouse (first left click), then right click what the crosshair is on
use_target() { click_at $((WIN_W / 2)) $((WIN_H / 2)) 1; click_at $((WIN_W / 2)) $((WIN_H / 2)) 3; sleep 0.8; }

shot() {
    xwd -id "$WIN" -silent -out "$W/$1.xwd" && python3 -I tools/mc/menu/xwd_to_ppm.py "$W/$1.xwd" "$W/$1.ppm" >/dev/null &&
        python3 -I -c "from PIL import Image; Image.open('$W/$1.ppm').save('$W/$1.png')" || bad "screenshot $1"
}

# server_data LABEL COMMAND PATTERN: run a `data get ...` command and require PATTERN in its answer
server_data() {
    local before; before=$(wc -l < "$W/server.log")
    cmd "$2"; sleep 0.7
    local got; got=$(tail -n +$((before + 1)) "$W/server.log" | grep -E 'has the following|No elements|Found no|Unable' | head -1)
    if echo "$got" | grep -qE -- "$3"; then ok "$1"; else bad "$1 (server said: ${got:-nothing})"; fi
}

finish() {
    grep -qiE 'panic|SIGSEGV' "$W/client.out" && bad "client panicked"
    [ $ERR -eq 0 ] && echo "RESULT $GATE: ok" || echo "RESULT $GATE: FAIL"
    exit $ERR
}

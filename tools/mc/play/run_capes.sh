#!/usr/bin/env bash
# tools/mc/play/run_capes.sh [off|gl|vk] -- capes on screen on the official 1.20.1 server: on another player seen from
# behind, on the own figure in third person, lifted by movement, gone under an elytra and with the skin part off.
# The profiles come from cape_proxy.py. `off` leaves the profiles without a cape and must fail with "no cape".
# Prints `RESULT mc-play-capes: ok|FAIL`.
set -uo pipefail
GATE=mc-play-capes
MODE=${1:-on}
WORLD_PROPS="network-compression-threshold=-1"
. "$(dirname "$0")/world_env.sh"
[ "$MODE" = gl ] && export MCPLAY_GL=1
[ "$MODE" = vk ] && export MCPLAY_GFX=vk
PROXY_PID=""; WEARER_PID=""; OTHER_PID=""
trap 'kill $PROXY_PID $WEARER_PID $OTHER_PID 2>/dev/null; world_cleanup' EXIT

magenta() { count "$1" 'r > 90 and b > 90 and g < r // 3'; }
said() { wait_for "mcplay: cape $1\$" 8 || bad "no '$1' line: the cape was not drawn that way"; }

# pull <player> <pitch>: moves a player south at a sprinting pace; one long jump would have faded before a slow frame
pull() {
    local i
    for i in $(seq 1 20); do cmd "tp $1 0.5 -60 $(awk "BEGIN { print 2.5 + $i * 0.8 }") 0 $2"; sleep 0.1; done
}

# wearer_up <options dir>: the second player, connected directly
wearer_up() {
    [ -n "$WEARER_PID" ] && kill "$WEARER_PID" 2>/dev/null && wait "$WEARER_PID" 2>/dev/null
    DISPLAY=:$OTHER MCPLAY_CONFIG="$1/m.cfg" MCPLAY_RUN_S=200 MCPLAY_VIEW=2 MCPLAY_FPS=10 MCPLAY_W=320 MCPLAY_H=180 MCPLAY_GL=0 MCPLAY_GFX= MCPLAY_CAM3P= \
        "$W/mcplay" 127.0.0.1 "$PORT" Wearer > "$W/$(basename "$1").wearer.out" 2>&1 & WEARER_PID=$!
    local i
    for i in $(seq 1 60); do [ "$(grep -c 'Wearer joined the game' "$W/server.log")" -ge "$2" ] && break; sleep 1; done
    sleep 2
    cmd "gamemode creative Wearer"
    cmd "tp Wearer 0.5 -60 2.5 0 0"
    sleep 4
}

world_up
mkdir -p "$W/on" "$W/hidden"
# options.txt is only read next to an existing launcher config
printf 'protocol=763\n' > "$W/on/m.cfg"
cp "$W/on/m.cfg" "$W/hidden/m.cfg"
echo "modelPart_cape:false" > "$W/hidden/options.txt"
# the second player gets a screen of its own: its window would cover the pictures
OTHER=$(bash tools/mc/pick_display.sh 200 70)
Xvfb :$OTHER -screen 0 640x360x24 >"$W/xvfb2.log" 2>&1 & OTHER_PID=$!
bash tools/mc/wait_display.sh $OTHER
export MCPLAY_SKIN_CACHE="$W/skins" MCPLAY_CONFIG="$W/on/m.cfg"
REAL_PORT=$PORT
PROXY_PORT=$(python3 -I -c 'import socket;s=socket.socket();s.bind(("127.0.0.1",0));print(s.getsockname()[1])')
python3 -I tools/mc/play/cape_proxy.py "$PROXY_PORT" "$REAL_PORT" "$MCPLAY_SKIN_CACHE" $([ "$MODE" = off ] && echo none) & PROXY_PID=$!
sleep 1

PORT=$PROXY_PORT
client_up 180
cmd "gamemode creative WorldA"
PORT=$REAL_PORT
wearer_up "$W/on" 1
cmd "tp WorldA 0.5 -60 0.5 0 10"
sleep 3
shot behind
n=$(magenta behind)
echo "  cape on the other player: $n pixels"
[ "$n" -gt 300 ] || bad "no cape on the other player ($n pixels)"
said other

cmd "item replace entity Wearer armor.chest with minecraft:elytra"
sleep 3
shot winged
n=$(magenta winged)
echo "  cape under an elytra: $n pixels"
[ "$n" -lt 20 ] || bad "the cape shows under an elytra ($n pixels)"
cmd "item replace entity Wearer armor.chest with minecraft:air"

pull Wearer 0
said "other lifted"

wearer_up "$W/hidden" 2
shot hidden
n=$(magenta hidden)
echo "  cape with the skin part off: $n pixels"
[ "$n" -lt 20 ] || bad "a switched off cape is drawn ($n pixels)"
kill "$WEARER_PID" 2>/dev/null; wait "$WEARER_PID" 2>/dev/null; WEARER_PID=""

# the own figure, seen from behind
kill "$PP" 2>/dev/null; wait "$PP" 2>/dev/null
sleep 2
export MCPLAY_CAM3P=1
PORT=$PROXY_PORT
client_up 90
cmd "gamemode creative WorldA"
sleep 3
shot own
n=$(magenta own)
echo "  own cape: $n pixels"
[ "$n" -gt 200 ] || bad "no cape on the own figure ($n pixels)"
said own
pull WorldA 10
said "own lifted"
finish

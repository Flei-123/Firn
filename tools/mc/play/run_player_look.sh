#!/usr/bin/env bash
# tools/mc/play/run_player_look.sh [off|gl|vk] -- what another player looks like and the selection outline, mcplay against the
# real 1.20.1 client: face brightness, arm pose with a held item, translucent outline partly hidden behind that player.
# `off` takes the item away before mcplay looks (negative control, must fail with "differs").
set -uo pipefail
GATE=mc-play-player-look
MODE=${1:-on}
. "$(dirname "$0")/world_env.sh"
. tools/mc/play/vanilla_client.sh
[ "$MODE" = gl ] && export MCPLAY_GL=1
[ "$MODE" = vk ] && export MCPLAY_GFX=vk
POSER_PID=""
trap '[ -n "$POSER_PID" ] && kill "$POSER_PID" 2>/dev/null; world_cleanup' EXIT

poser_up() {
    MCPLAY_RUN_S=400 MCPLAY_VIEW=2 MCPLAY_FPS=10 MCPLAY_W=320 MCPLAY_H=180 MCPLAY_GL=0 MCPLAY_GFX= \
        "$W/mcplay" 127.0.0.1 "$PORT" Poser > "$W/poser.out" 2>&1 & POSER_PID=$!
    local i
    for i in $(seq 1 90); do grep -q "Poser joined the game" "$W/server.log" 2>/dev/null && return 0; sleep 1; done
    die "the second player did not join"
}

# Vanilla lets the body lag up to 50 degrees behind the head. Turning past the goal from behind drags it exactly onto the goal.
poser_turn() {
    local yaw
    for yaw in $(($1 - 70)) $(($1 + 50)) "$1"; do cmd "tp Poser 1.05 -60 3.0 $yaw 0"; sleep 3; done
}

look() { cmd "tp $1 0.5 -60 0.5 0 0"; sleep 5; }

check() { # picture, name, x0 y0 x1 y1, kind, limit
    local picture=$1
    shift
    python3 -I tools/mc/play/player_look_compare.py "$W/mc_$picture.png" "$W/van_$picture.png" "$@" | tee "$W/cmp.txt"
    grep -q ' ok$' "$W/cmp.txt" || ERR=1
}

world_up
vanilla_available || die "no vanilla client in $VANREF"
cmd "fill -3 -60 4 4 -57 4 minecraft:white_concrete"
poser_up
cmd "gamemode creative Poser"
# in place before anyone looks: a first walk to the spot would turn the body into the walking direction
cmd "tp Poser 1.05 -60 3.0 180 0"
cmd "item replace entity Poser armor.chest with minecraft:iron_chestplate"
cmd "item replace entity Poser weapon.mainhand with minecraft:stick"

vanilla_up || die "the vanilla client did not join"
vanilla_calm || die "a vanilla toast stayed on the screen"
cmd "gamemode creative $VAN_NAME"
poser_turn 180; look "$VAN_NAME"; vanilla_shot van_front
poser_turn 90; look "$VAN_NAME"; vanilla_shot van_side
vanilla_down
sleep 2

[ "$MODE" = off ] && cmd "item replace entity Poser weapon.mainhand with minecraft:air"
client_up 90
cmd "gamemode creative WorldA"
poser_turn 180; look WorldA; shot mc_front
poser_turn 90; look WorldA; shot mc_side

check front face 240 158 276 198 color 14
check front outline 314 145 366 233 outline 75
check front hidden 286 148 314 232 shape 6
check side arm 225 190 300 270 shape 6

[ "$ERR" = 0 ] && echo "RESULT $GATE: ok" && exit 0
echo "RESULT $GATE: FAIL"
exit 1

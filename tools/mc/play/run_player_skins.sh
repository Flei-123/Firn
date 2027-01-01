#!/usr/bin/env bash
# tools/mc/play/run_player_skins.sh [off|gl|vk] -- another player (offline profile, so a default skin of the jar picked by
# UUID) in front of the viewer, mcplay against the real 1.20.1 client. `off` shows mcplay a player of another name, hence
# another skin (negative control, must fail with "differs").
set -uo pipefail
GATE=mc-play-player-skins
MODE=${1:-on}
. "$(dirname "$0")/world_env.sh"
. tools/mc/play/vanilla_client.sh
[ "$MODE" = gl ] && export MCPLAY_GL=1
[ "$MODE" = vk ] && export MCPLAY_GFX=vk
MODEL=WorldB
MP=""

# model_up <name>: a second client that only stands there, two blocks in front of the viewer and facing it
model_up() {
    [ -n "$MP" ] && kill "$MP" 2>/dev/null && wait "$MP" 2>/dev/null
    env -u MCPLAY_GL -u MCPLAY_GFX MCPLAY_RUN_S=150 MCPLAY_VIEW=2 MCPLAY_FPS=5 MCPLAY_W=320 MCPLAY_H=180 "$W/mcplay" 127.0.0.1 "$PORT" "$1" > "$W/model.out" 2>&1 & MP=$!
    local i
    for i in $(seq 1 90); do grep -q "$1 joined the game" "$W/server.log" 2>/dev/null && break; sleep 1; done
    sleep 2
    cmd "tp $1 0.5 -60 2.5 180 0"
}

scene() {
    cmd "clear $1"
    cmd "tp $1 0.5 -60 0.5 0 0"
    cmd "tp $MODEL 0.5 -60 2.5 180 0"
    sleep 6
}

world_up
vanilla_available || die "no vanilla client in $VANREF"
cmd "fill -4 -61 4 4 -55 4 minecraft:stone"

vanilla_up || die "the vanilla client did not join"
vanilla_calm || die "a vanilla toast stayed on the screen"
model_up "$MODEL"
scene "$VAN_NAME"; vanilla_shot van
vanilla_down
sleep 2

[ "$MODE" = off ] && { cmd "kick $MODEL"; MODEL=WorldD; model_up "$MODEL"; }
client_up 60
scene WorldA; shot mc
kill "$MP" 2>/dev/null
# the head: arm poses are animations of their own, the name tag and the hand stay outside
python3 -I tools/mc/play/region_compare.py "$W/mc.png" "$W/van.png" player-head 292 146 348 206 8 | tee "$W/cmp.txt"
grep -q FAIL "$W/cmp.txt" && ERR=1
finish

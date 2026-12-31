#!/usr/bin/env bash
# tools/mc/play/run_objects.sh [off|gl|vk] -- minecart and armour stand of the official 1.20.1 server drawn as textured models.
# `off` is the negative control (MCPLAY_OBJECT_MODELS=0 keeps the boxes, must fail); `gl` / `vk` run on those back ends.
# Prints `RESULT mc-play-objects: ok|FAIL`.
set -uo pipefail
GATE=mc-play-objects
MODE=${1:-on}
. "$(dirname "$0")/world_env.sh"
[ "$MODE" = off ] && export MCPLAY_OBJECT_MODELS=0
[ "$MODE" = gl ] && export MCPLAY_GL=1
[ "$MODE" = vk ] && export MCPLAY_GFX=vk

world_up
client_up 45
cmd "setblock -2 -60 4 minecraft:rail[shape=east_west]"
cmd "summon minecraft:minecart -1.5 -60 4.5"
cmd "summon minecraft:armor_stand 1.5 -60 3.5 {Rotation:[180f,0f]}"
sleep 4
shot objects
# the minecart is dark grey iron, the stand light oak wood
IRON=$(count objects 'abs(r - g) < 10 and abs(g - b) < 10 and 25 < r < 140')
WOOD=$(count objects 'r > 110 and 70 < g < r - 20 and b < g - 20')
echo "  iron pixels=$IRON wood pixels=$WOOD"
grep -E 'mcplay: object models' "$W/a.out" | head -2
grep -q 'object models first=' "$W/a.out" || bad "no object model was drawn"
[ "$IRON" -gt 1500 ] || bad "no minecart"
[ "$WOOD" -gt 200 ] || bad "no armour stand"
finish

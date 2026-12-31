#!/usr/bin/env bash
# tools/mc/play/run_block_models.sh [off|gl|vk] -- chests, beds and shulker boxes of the official 1.20.1 server drawn as models.
# `off` is the negative control: MCPLAY_BLOCK_MODELS=0 must fail. `gl` / `vk` run the same on the OpenGL / Vulkan back end.
# Prints `RESULT mc-play-block-models: ok|FAIL`.
set -uo pipefail
GATE=mc-play-block-models
MODE=${1:-on}
. "$(dirname "$0")/world_env.sh"
[ "$MODE" = off ] && export MCPLAY_BLOCK_MODELS=0
[ "$MODE" = gl ] && export MCPLAY_GL=1
[ "$MODE" = vk ] && export MCPLAY_GFX=vk
world_up
client_up 45
# the player looks towards +z, so things facing north show their front; east is on the left of the picture
cmd "setblock 2 -60 4 minecraft:chest[facing=north]"
cmd "setblock 1 -60 4 minecraft:ender_chest[facing=north]"
cmd "setblock -1 -60 4 minecraft:chest[facing=north,type=left]"
cmd "setblock 0 -60 4 minecraft:chest[facing=north,type=right]"
cmd "setblock -2 -60 4 minecraft:lime_shulker_box"
cmd "setblock 2 -60 3 minecraft:red_bed[facing=east,part=foot]"
cmd "setblock 3 -60 3 minecraft:red_bed[facing=east,part=head]"
sleep 4
shot blocks
LIME=$(count blocks 'g > 80 and r > 40 and r < g * 3 // 4 and b < g // 3')
RED=$(count blocks 'r > 80 and g < r // 3 and b < r // 3')
echo "  lime pixels=$LIME red pixels=$RED"
grep -E 'mcplay: block models' "$W/a.out" | sed -n '1p;$p'
grep -q 'block models found=7' "$W/a.out" || bad "the client did not find the 7 model blocks"
[ "$LIME" -gt 300 ] || bad "no lime shulker box"
[ "$RED" -gt 300 ] || bad "no red bed"
finish

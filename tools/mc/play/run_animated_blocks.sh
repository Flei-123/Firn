#!/usr/bin/env bash
# tools/mc/play/run_animated_blocks.sh [on|off|gl|vk] -- the official 1.20.1 server's spawner, conduit, end portal, gateway and
# powered head: the mob in the cage, the turning conduit, the star field, the beam and the moving ears. `off`
# (MCPLAY_BLOCK_MODELS=0) is the negative control. Prints `RESULT mc-play-animated-blocks: ok|FAIL`.
set -uo pipefail
GATE=mc-play-animated-blocks
MODE=${1:-on}
. "$(dirname "$0")/world_env.sh"
[ "$MODE" = off ] && export MCPLAY_BLOCK_MODELS=0
[ "$MODE" = gl ] && export MCPLAY_GL=1
[ "$MODE" = vk ] && export MCPLAY_GFX=vk
world_up
client_up 120
cmd 'setblock 2 -59 5 minecraft:spawner{SpawnData:{entity:{id:"minecraft:zombie"}}}'
# conduit: water all around it and a ring of sixteen frame blocks, in a glass box that keeps the water in
cmd "fill -6 -60 6 -2 -56 10 minecraft:glass hollow"
cmd "fill -5 -59 7 -3 -57 9 minecraft:water"
for side in "-6 -58 6 -2 -58 6" "-6 -58 10 -2 -58 10" "-6 -58 7 -6 -58 9" "-2 -58 7 -2 -58 9"; do cmd "fill $side minecraft:prismarine"; done
cmd "setblock -4 -58 8 minecraft:conduit[waterlogged=true]"
cmd "setblock 0 -60 4 minecraft:end_portal"
cmd "setblock -1 -60 3 minecraft:redstone_block"
cmd "setblock -1 -59 3 minecraft:piglin_head[rotation=8]"
sleep 2
cmd "setblock 4 -58 7 minecraft:end_gateway{Age:0L}"
wait_for 'gateway beam drawn=true' 20 || bad "no gateway beam"
sleep 2
shot animated
wait_for 'spawner mobs=1' 20 || bad "no mob in the spawner"
wait_for 'conduits active=1' 20 || bad "the conduit did not wake up"
wait_for 'powered head at' 5 || bad "the powered head does not move"
MAGENTA=$(count animated 'r > 120 and b > 120 and g < r * 2 // 3 and g < b * 2 // 3')
echo "  magenta beam pixels=$MAGENTA"
[ "$MAGENTA" -gt 150 ] || bad "the beam is not on the screen"
shot later
finish

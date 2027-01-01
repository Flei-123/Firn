#!/usr/bin/env bash
# tools/mc/play/run_glow.sh [off|gl|vk] -- the glowing effect on the official 1.20.1 server: a zombie behind a stone wall,
# in a red team, must show a red outline through the wall. `off` summons it without Glowing and must fail.
# Prints `RESULT mc-play-glow: ok|FAIL`.
set -uo pipefail
GATE=mc-play-glow
MODE=${1:-on}
. "$(dirname "$0")/world_env.sh"
[ "$MODE" = gl ] && export MCPLAY_GL=1
[ "$MODE" = vk ] && export MCPLAY_GFX=vk
GLOW='Glowing:1b,'
[ "$MODE" = off ] && GLOW=''
RED='r > 240 and 70 < g < 100 and 70 < b < 100' # chat colour red

world_up
client_up 120
cmd "difficulty easy"
cmd "team add reds"
cmd "team modify reds color red"
cmd "fill -3 -60 4 3 -57 4 minecraft:stone"
cmd "summon minecraft:zombie 0.5 -60 6.5 {${GLOW}NoAI:1b,Silent:1b,PersistenceRequired:1b,Team:\"reds\",Tags:[\"g\"]}"
cmd "team join reds @e[tag=g]"
sleep 5
shot glow
n=$(count glow "$RED")
echo "outline pixels=$n"
[ "$n" -ge 150 ] || bad "no red outline through the wall ($n pixels)"
# a filled silhouette would be an overlay, not an outline
[ "$n" -le 4000 ] || bad "the outline fills the mob ($n pixels)"
finish

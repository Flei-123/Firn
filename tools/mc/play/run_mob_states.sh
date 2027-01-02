#!/usr/bin/env bash
# tools/mc/play/run_mob_states.sh [off|gl|vk] -- state dependent poses on the official 1.20.1 server: an enderman carrying a
# block must show it, next to a pillager holding its crossbow (screenshot states.png; the arm angles themselves are compared
# by run_mob_anims.sh and tests/8401). `off` summons the enderman empty handed and must fail.
# Prints `RESULT mc-play-mob-states: ok|FAIL`.
set -uo pipefail
GATE=mc-play-mob-states
MODE=${1:-on}
. "$(dirname "$0")/world_env.sh"
[ "$MODE" = gl ] && export MCPLAY_GL=1
[ "$MODE" = vk ] && export MCPLAY_GFX=vk
export WORLD_PROPS="spawn-monsters=true"
RED='r > 110 and g < 30 and b < 30' # a redstone block in daylight

STILL='NoAI:1b,Silent:1b,PersistenceRequired:1b,Invulnerable:1b,Rotation:[180f,0f]'
CARRIED=',carriedBlockState:{Name:"minecraft:redstone_block"}'
[ "$MODE" = off ] && CARRIED=''

world_up
client_up 90
cmd "difficulty easy" # peaceful would remove the monsters
cmd "summon minecraft:enderman -0.8 -60 4.5 {$STILL$CARRIED}"
cmd "summon minecraft:pillager 1.8 -60 4.5 {$STILL,HandItems:[{id:\"minecraft:crossbow\",Count:1b},{}]}"
sleep 6
shot states
red=$(count states "$RED")
echo "  red pixels of the carried block: $red"
[ "$red" -gt 300 ] || bad "the enderman carries nothing ($red red pixels)"
finish

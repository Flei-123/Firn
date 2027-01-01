#!/usr/bin/env bash
# tools/mc/play/run_sign_models.sh [off|gl|vk] -- signs of the official 1.20.1 server drawn as models with their text: dyed and
# glowing front sides, a back side seen from behind, and a colour set by the JSON text. `off` is the negative control: MCPLAY_BLOCK_MODELS=0 must fail.
# Prints `RESULT mc-play-sign-models: ok|FAIL`.
set -uo pipefail
GATE=mc-play-sign-models
MODE=${1:-on}
. "$(dirname "$0")/world_env.sh"
[ "$MODE" = off ] && export MCPLAY_BLOCK_MODELS=0
[ "$MODE" = gl ] && export MCPLAY_GL=1
[ "$MODE" = vk ] && export MCPLAY_GFX=vk

# side <key> <colour> <glow> <text>: SNBT of one sign side with the text on all four lines
side() {
    local m="'\"$4\"'"
    echo "$1:{messages:[$m,$m,$m,$m],color:\"$2\",has_glowing_text:$3b}"
}

world_up
client_up 45
cmd "setblock 1 -60 3 minecraft:oak_sign[rotation=8]{$(side front_text red 0 MMMMMM)}"
cmd "setblock -1 -60 3 minecraft:birch_sign[rotation=0]{$(side front_text red 0 ''),$(side back_text blue 0 MMMMMM)}"
cmd "setblock 0 -59 4 minecraft:stone"
cmd "setblock 0 -59 3 minecraft:spruce_wall_sign[facing=north]{$(side front_text lime 1 MMMMMM)}"
cmd "setblock 0 -58 3 minecraft:stone"
cmd "setblock 2 -59 3 minecraft:cherry_hanging_sign[rotation=8]{$(side front_text purple 1 MMMMMM)}"
# the colour set by the JSON text itself wins over the dye
json="'{\"text\":\"MMMMMM\",\"color\":\"aqua\"}'"
cmd "setblock -2 -60 3 minecraft:oak_sign[rotation=8]{front_text:{messages:[$json,$json,$json,$json],color:\"black\",has_glowing_text:0b}}"
sleep 5
shot signs
RED=$(count signs 'r > 60 and g < r // 4 and b < r // 4')
BLUE=$(count signs 'b > 60 and r < b // 4 and g < b // 4')
LIME=$(count signs 'g > 200 and r > 150 and r < 220 and b < 40')
PURPLE=$(count signs 'b > 200 and r > 130 and r < 200 and g < 60')
AQUA=$(count signs 'g > 150 and b > 150 and r < g // 2')
echo "  red=$RED blue=$BLUE lime=$LIME purple=$PURPLE aqua=$AQUA"
grep -E 'mcplay: block models' "$W/a.out" | sed -n '1p;$p'
[ "$RED" -gt 60 ] || bad "no red text on the standing sign"
[ "$BLUE" -gt 60 ] || bad "no blue text on the back of the turned sign"
[ "$LIME" -gt 60 ] || bad "no glowing lime text on the wall sign"
[ "$PURPLE" -gt 60 ] || bad "no glowing purple text on the hanging sign"
[ "$AQUA" -gt 60 ] || bad "the text's own colour was not drawn"
finish

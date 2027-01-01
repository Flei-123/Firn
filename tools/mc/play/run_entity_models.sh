#!/usr/bin/env bash
# tools/mc/play/run_entity_models.sh [off|gl|vk] -- banners with patterns, heads, the books of lectern and enchanting table,
# bell, campfire food, decorated pot, beacon beam and end portal of the official 1.20.1 server drawn as models. `off` is the
# negative control: MCPLAY_BLOCK_MODELS=0 must fail. Prints `RESULT mc-play-entity-models: ok|FAIL`.
set -uo pipefail
GATE=mc-play-entity-models
MODE=${1:-on}
. "$(dirname "$0")/world_env.sh"
[ "$MODE" = off ] && export MCPLAY_BLOCK_MODELS=0
[ "$MODE" = gl ] && export MCPLAY_GL=1
[ "$MODE" = vk ] && export MCPLAY_GFX=vk
world_up
client_up 60
cmd 'setblock 3 -60 5 minecraft:white_banner[rotation=8]{Patterns:[{Pattern:"bs",Color:14},{Pattern:"ts",Color:11},{Pattern:"mc",Color:13}]}'
cmd "setblock 2 -60 3 minecraft:creeper_head[rotation=0]"
cmd "setblock 1 -60 3 minecraft:skeleton_skull[rotation=0]"
cmd "setblock 0 -60 3 minecraft:piglin_head[rotation=0]"
cmd "setblock -1 -60 3 minecraft:player_head[rotation=0]"
cmd 'setblock -2 -60 3 minecraft:campfire[lit=false,facing=north]{Items:[{Slot:0b,id:"minecraft:porkchop",Count:1b},{Slot:1b,id:"minecraft:apple",Count:1b},{Slot:2b,id:"minecraft:cod",Count:1b},{Slot:3b,id:"minecraft:potato",Count:1b}]}'
cmd 'setblock 2 -60 5 minecraft:lectern[facing=north,has_book=true]{Book:{id:"minecraft:writable_book",Count:1b}}'
cmd "setblock 1 -60 5 minecraft:enchanting_table"
cmd "setblock 0 -60 5 minecraft:bell[facing=north,attachment=floor]"
cmd 'setblock -1 -60 5 minecraft:decorated_pot[facing=north]{sherds:["minecraft:brick","minecraft:brick","minecraft:brick","minecraft:skull_pottery_sherd"]}'
cmd "fill -4 -61 4 -2 -61 6 minecraft:iron_block"
cmd "setblock -3 -60 5 minecraft:beacon"
cmd "setblock -3 -59 5 minecraft:red_stained_glass"
cmd "setblock 4 -60 4 minecraft:end_portal"
sleep 20 # a loaded host meshes the changed chunks late
shot models
RED=$(count models 'r > 100 and g < r // 3 and b < r // 3')
CREEPER=$(count models 'g > 100 and r < g * 2 // 3 and b < g * 2 // 3 and r + 25 < g and b > 30')
# the ground around the heads must not have holes: their cubes are gone, the faces under them have to stay
HOLE=$(python3 -I -c 'import sys; from PIL import Image; print(sum(1 for p in Image.open(sys.argv[1]).convert("RGB").crop((120, 268, 450, 292)).getdata() if sum(p) < 20))' "$W/models.png")
echo "  red=$RED creeper=$CREEPER hole=$HOLE"
grep -E 'mcplay: block models' "$W/a.out" | sed -n '1p;$p'
grep -q 'block models found=12' "$W/a.out" || bad "the client did not find the 12 model blocks"
[ "$RED" -gt 1000 ] || bad "no red beacon beam and banner"
if [ "$MODE" != off ]; then [ "$HOLE" -lt 300 ] || bad "the ground under the heads is missing"; fi
finish

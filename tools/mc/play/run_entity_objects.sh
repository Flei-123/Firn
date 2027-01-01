#!/usr/bin/env bash
# tools/mc/play/run_entity_objects.sh [off|gl|vk] -- every object entity of the official 1.20.1 server is drawn with its model.
# `off` is the negative control (MCPLAY_OBJECT_MODELS=0, must fail); `gl` / `vk` run on those back ends.
# Prints `RESULT mc-play-entity-objects: ok|FAIL`.
set -uo pipefail
GATE=mc-play-entity-objects
MODE=${1:-on}
. "$(dirname "$0")/world_env.sh"
[ "$MODE" = off ] && export MCPLAY_OBJECT_MODELS=0
[ "$MODE" = gl ] && export MCPLAY_GL=1
[ "$MODE" = vk ] && export MCPLAY_GFX=vk

world_up
client_up 120
cmd "fill -6 -60 7 6 -56 7 minecraft:stone"
cmd "setblock 5 -60 4 minecraft:rail[shape=ascending_east]"
cmd "summon minecraft:chest_minecart 5.5 -60 4.5"
cmd "summon minecraft:armor_stand 3.5 -60 4.5 {Rotation:[180f,0f],ShowArms:1b,Pose:{LeftArm:[-90f,0f,0f],Head:[0f,30f,0f]}}"
cmd "summon minecraft:boat -3.5 -60 4.5 {Type:\"birch\"}"
cmd "summon minecraft:tnt -1.5 -60 5.5 {Fuse:1200s}"
cmd "summon minecraft:falling_block 1.5 -58.5 5.5 {BlockState:{Name:\"minecraft:pumpkin\"},NoGravity:1b,Time:1}"
cmd "summon minecraft:item 0.5 -59.5 3.5 {Item:{id:\"minecraft:diamond_sword\",Count:1b},PickupDelay:32767,NoGravity:1b}"
cmd "summon minecraft:item_frame 2 -58 6 {Facing:2b,Fixed:1b,Item:{id:\"minecraft:apple\",Count:1b}}"
cmd "summon minecraft:glow_item_frame 3 -58 6 {Facing:2b,Fixed:1b,Item:{id:\"minecraft:filled_map\",Count:1b,tag:{map:0}}}"
cmd "summon minecraft:painting -2 -58 6 {facing:2b,variant:\"minecraft:wanderer\"}"
cmd "summon minecraft:end_crystal -5.5 -59 5.5 {ShowBottom:1b}"
cmd "summon minecraft:arrow -0.5 -58.5 4.0 {NoGravity:1b,Rotation:[90f,0f]}"
cmd "summon minecraft:trident 0.5 -58.3 4.5 {NoGravity:1b}"
cmd "summon minecraft:snowball 1.2 -58.5 4.0 {NoGravity:1b}"
cmd "summon minecraft:experience_orb 6.5 -58 6.5 {Value:40}"
sleep 6
shot objects
grep -E 'mcplay: object models' "$W/a.out" | sort -t= -k2 -n
# drawer numbers of lib/mc/client/objects/kinds.fi
for k in 0:minecart 1:armor_stand 2:boat 7:dropped 8:falling 9:tnt 10:crystal 11:item_frame 12:glow_frame 13:painting 4:arrow 6:trident 15:snowball 14:orb; do
    grep -q "object models kind=${k%%:*} " "$W/a.out" || bad "no ${k#*:} drawn"
done
finish

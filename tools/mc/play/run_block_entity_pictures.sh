#!/usr/bin/env bash
# tools/mc/play/run_block_entity_pictures.sh [off|gl|vk] -- a row of block entities (chest, banner, sign, pot, skull, bell,
# shulker box, bed), mcplay against the real 1.20.1 client, block by block. `off` removes the blocks before mcplay looks
# (negative control, must fail with "differs").
set -uo pipefail
GATE=mc-play-block-entity-pictures
MODE=${1:-on}
. "$(dirname "$0")/world_env.sh"
. tools/mc/play/vanilla_client.sh
[ "$MODE" = gl ] && export MCPLAY_GL=1
[ "$MODE" = vk ] && export MCPLAY_GFX=vk
# allowed mean colour difference per block after equalising the brightness
LIMIT=${PICTURE_LIMIT:-14}

place() {
    cmd "setblock 3 -60 4 minecraft:chest[facing=north]"
    cmd "setblock 2 -60 4 minecraft:white_banner[rotation=8]{Patterns:[{Pattern:\"cr\",Color:14},{Pattern:\"bo\",Color:11}]}"
    cmd "setblock 1 -60 4 minecraft:oak_sign[rotation=8]{front_text:{messages:['{\"text\":\"Hello\"}','{\"text\":\"block\"}','{\"text\":\"world\",\"color\":\"red\"}','{\"text\":\"\"}']}}"
    cmd "setblock 0 -60 4 minecraft:decorated_pot"
    cmd "setblock -1 -60 4 minecraft:skeleton_skull[rotation=0]"
    cmd "setblock -2 -60 4 minecraft:bell[attachment=floor,facing=north]"
    cmd "setblock -3 -60 4 minecraft:red_shulker_box[facing=up]"
    cmd "setblock 4 -60 4 minecraft:blue_bed[part=foot,facing=south]"
    cmd "setblock 4 -60 5 minecraft:blue_bed[part=head,facing=south]"
}

scene() {
    cmd "clear $1"
    cmd "tp $1 0.5 -59 0.5 0 20"
    sleep 7
}

world_up
vanilla_available || die "no vanilla client in $VANREF"
place

vanilla_up || die "the vanilla client did not join"
vanilla_calm || die "a vanilla toast stayed on the screen"
cmd "gamemode creative $VAN_NAME"
cmd "item replace entity $VAN_NAME hotbar.8 with stick"
scene "$VAN_NAME"; vanilla_shot van
vanilla_down
sleep 2

[ "$MODE" = off ] && cmd "fill -3 -60 4 4 -58 5 minecraft:air"
client_up 60
scene WorldA; shot mc
# name and column range of every block in the 640 x 360 picture; all stand in the same rows
while read -r name x0 x1; do
    python3 -I tools/mc/play/region_compare.py "$W/mc.png" "$W/van.png" "$name" "$x0" 70 "$x1" 205 "$LIMIT" | tee "$W/cmp.txt"
    grep -q FAIL "$W/cmp.txt" && ERR=1
done <<'COLUMNS'
bed 5 78
chest 78 148
banner 150 220
sign 223 288
pot 290 352
skull 362 403
bell 408 476
shulker 480 576
COLUMNS
finish

#!/usr/bin/env bash
# tools/mc/play/run_item_patterns.sh [off|gl|vk] -- banner and shield patterns from item data (hotbar icons, shield and banner in item
# frames), mcplay against the real 1.20.1 client. `off` gives mcplay the same items without their
# pattern data (negative control, must fail with "missing").
set -uo pipefail
GATE=mc-play-item-patterns
MODE=${1:-on}
. "$(dirname "$0")/world_env.sh"
. tools/mc/play/vanilla_client.sh
[ "$MODE" = gl ] && export MCPLAY_GL=1
[ "$MODE" = vk ] && export MCPLAY_GFX=vk

BANNER='white_banner{BlockEntityTag:{Patterns:[{Pattern:"ls",Color:14},{Pattern:"rs",Color:5},{Pattern:"ts",Color:11}]}}'
SHIELD='shield{BlockEntityTag:{Base:4,Patterns:[{Pattern:"cr",Color:14}]}}'

# scene <player> <banner stack> <shield stack>
scene() {
    cmd "clear $1"
    cmd "item replace entity $1 hotbar.0 with $2"
    cmd "item replace entity $1 hotbar.1 with $3"
    cmd "item replace entity $1 weapon.offhand with $3"
    cmd "kill @e[type=minecraft:item_frame]"
    cmd "summon minecraft:item_frame 0.5 -59 2.5 {Facing:2b,Item:{id:\"minecraft:white_banner\",Count:1b,tag:${2#white_banner}}}"
    cmd "summon minecraft:item_frame -0.5 -59 2.5 {Facing:2b,Item:{id:\"minecraft:shield\",Count:1b,tag:${3#shield}}}"
    cmd "tp $1 0.5 -60 0.5 0 0"
    cmd "item replace entity $1 hotbar.8 with stick"
    sleep 6
}

# compare <region name> <box> <tolerance> <colours...>
compare() {
    local name=$1 box=$2 tol=$3; shift 3
    python3 -I tools/mc/play/hue_compare.py "$W/mc.png" "$W/van.png" "$name" $box "$tol" "$@" | tee "$W/cmp.txt"
    grep -q FAIL "$W/cmp.txt" && ERR=1
}

world_up
vanilla_available || die "no vanilla client in $VANREF"
cmd "fill -4 -61 3 4 -55 3 minecraft:stone"

vanilla_up || die "the vanilla client did not join"
vanilla_calm || die "a vanilla toast stayed on the screen"
cmd "gamemode creative $VAN_NAME"
scene "$VAN_NAME" "$BANNER" "$SHIELD"; vanilla_shot van
vanilla_down
sleep 2

[ "$MODE" = off ] && { BANNER='white_banner{}'; SHIELD='shield{}'; }
client_up 60
scene WorldA "$BANNER" "$SHIELD"; shot mc
compare banner-icon "229 340 250 358" 2 red lime blue
compare shield-icon "250 340 270 358" 2 red yellow
compare banner-frame "260 140 370 250" 5 red lime blue
compare shield-frame "370 140 470 250" 5 red yellow
finish

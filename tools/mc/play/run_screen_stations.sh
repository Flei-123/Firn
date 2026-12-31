#!/usr/bin/env bash
# tools/mc/play/run_screen_stations.sh -- stonecutter and loom buttons against the official 1.20.1 server: a recipe and a pattern are
# picked with the mouse, the result is taken out, the player's inventory on the server is the check. Prints `RESULT mc-screen-stations`.
set -uo pipefail
GATE=mc-screen-stations
. "$(dirname "$0")/screen_env.sh"
PW=176; PH=166
start_server
start_client

station() { # BLOCK ITEM...
    WINDOW=$1
    cmd "kill @e[type=item]"; cmd "clear $NAME"
    cmd "setblock 0 -60 2 minecraft:$1"
    shift
    for item in "$@"; do cmd "give $NAME minecraft:$item"; done
    cmd "tp $NAME 0.5 -60 0.5 0 35"
    sleep 2
    use_target
    # under load the window opens late and clicks before that are lost: wait for the client to draw it
    wait_log "$W/client.out" "mcplay: $WINDOW " 30 || bad "$WINDOW window did not open"
    sleep 1
}

station stonecutter stone
gui_click $PW $PH 16 150   # stone from hotbar slot 1
gui_click $PW $PH 28 41    # into the input
wait_log "$W/client.out" 'stonecutter input=1 buttons=7' 30 || bad "no recipe buttons for stone"
shot stonecutter
# buttons sorted like vanilla: chiseled bricks, brick slab, brick stairs, ... -> the third one
if [ "${SCREEN_NEG:-0}" != 1 ]; then gui_click $PW $PH 92 23; fi
sleep 4
shot stonecutter_picked
gui_click $PW $PH 151 41   # take the result
gui_click $PW $PH 34 150   # into hotbar slot 2
sleep 3 # the server handles the clicks a few ticks later when loaded
server_data "stonecutter made stone brick stairs" "data get entity $NAME Inventory" 'minecraft:stone_brick_stairs'
key Escape

station loom white_banner red_dye
gui_click $PW $PH 16 150
gui_click $PW $PH 21 34    # banner slot
gui_click $PW $PH 34 150
gui_click $PW $PH 41 34    # dye slot
wait_log "$W/client.out" 'loom buttons=34' 30 || bad "no pattern buttons"
shot loom
# no_item_required patterns in tag order: the sixth button is the top stripe
if [ "${SCREEN_NEG:-0}" != 1 ]; then gui_click $PW $PH 81 34; fi
sleep 4 # the result slot follows the click by a server round trip
shot loom_picked
gui_click $PW $PH 151 65   # take the banner
gui_click $PW $PH 52 150   # into hotbar slot 3
sleep 4
server_data "loom made a red top stripe" "data get entity $NAME Inventory" 'Pattern: "ts", Color: 14|Color: 14, Pattern: "ts"'
grep -E 'mcplay: (recipes|stonecutter|loom)' "$W/client.out" | head -12
finish

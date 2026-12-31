#!/usr/bin/env bash
# tools/mc/play/run_screen_beacon.sh -- beacon window against the official 1.20.1 server: full pyramid, emerald as payment, Speed +
# Regeneration picked with the mouse; the server's block data is the check. Cancel must change nothing. Prints `RESULT mc-screen-beacon`.
set -uo pipefail
GATE=mc-screen-beacon
. "$(dirname "$0")/screen_env.sh"
BW=230; BH=219
start_server
start_client
cmd "fill -4 -63 -1 4 -63 7 minecraft:iron_block"
cmd "fill -3 -62 0 3 -62 6 minecraft:iron_block"
cmd "fill -2 -61 1 2 -61 5 minecraft:iron_block"
cmd "fill -1 -60 2 1 -60 4 minecraft:iron_block"
cmd "setblock 0 -59 3 minecraft:beacon"
cmd "tp $NAME 0.5 -60 0.5 0 0"
cmd "give $NAME minecraft:emerald 1"
sleep 5 # the beacon counts its levels every 80 ticks
server_data "pyramid gives 4 levels" "data get block 0 -59 3 Levels" 'data: 4$'

use_target
gui_click $BW $BH 44 203   # hotbar slot 1
xdotool keydown shift; gui_click $BW $BH 44 203; xdotool keyup shift; sleep 0.5
gui_click $BW $BH 64 33    # Speed
shot picked
gui_click $BW $BH 201 118  # Cancel
server_data "cancel leaves the beacon unset" "data get block 0 -59 3 Primary" 'data: -1$'
# vanilla drops the payment on closing: clear it and hand out a fresh one
cmd "kill @e[type=item]"
cmd "clear $NAME"
cmd "give $NAME minecraft:emerald 1"
sleep 1

use_target
gui_click $BW $BH 44 203
xdotool keydown shift; gui_click $BW $BH 44 203; xdotool keyup shift; sleep 0.5
gui_click $BW $BH 64 33    # Speed
gui_click $BW $BH 155 58   # Regeneration
shot confirm
if [ "${SCREEN_NEG:-0}" != 1 ]; then gui_click $BW $BH 175 118; fi
server_data "primary is Speed (1)" "data get block 0 -59 3 Primary" 'data: 1$'
server_data "secondary is Regeneration (10)" "data get block 0 -59 3 Secondary" 'data: 10$'
finish

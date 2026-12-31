#!/usr/bin/env bash
# tools/mc/play/run_screen_sign.sh -- sign editor against the official 1.20.1 server: place a sign, type two lines, Done; reopen it,
# append to the first line (prefill); the server's block data is the check. Prints `RESULT mc-screen-sign`.
set -uo pipefail
GATE=mc-screen-sign
. "$(dirname "$0")/screen_env.sh"
start_server
start_client
cmd "setblock 0 -59 3 minecraft:stone"
cmd "tp $NAME 0.5 -60 0.5 0 0"
cmd "give $NAME minecraft:oak_sign 1"
sleep 3
use_target # places the sign on the stone's north face; the server opens the editor
wait_log "$W/client.out" 'sign editor open' 15 || bad "editor did not open after placing"
xdotool type --delay 80 "Hello"
key Return
if [ "${SCREEN_NEG:-0}" != 1 ]; then xdotool type --delay 80 "Firn"; fi
sleep 0.5
shot sign_edit
key Escape
server_data "front text line 1" "data get block 0 -59 2 front_text.messages[0]" 'Hello'
server_data "front text line 2" "data get block 0 -59 2 front_text.messages[1]" 'Firn'

click_at $((WIN_W / 2)) $((WIN_H / 2)) 3 # right click the sign again
wait_log "$W/client.out" 'sign editor open known=true' 15 || bad "editor did not prefill the sign"
sleep 2 # a loaded machine draws the editor a few frames late
xdotool type --delay 80 "!"
shot sign_again
click_at $((WIN_W / 2)) $(( (WIN_H / GUI_S / 4 + 154) * GUI_S )) 1 # Done
server_data "appended to the stored line" "data get block 0 -59 2 front_text.messages[0]" 'Hello!'
server_data "other line kept" "data get block 0 -59 2 front_text.messages[1]" 'Firn'

# a hanging sign of another wood: the editor shows its own board and keeps the text (screenshot for the look)
cmd "clear $NAME"
cmd "setblock 0 -58 3 minecraft:stone"
cmd "setblock 0 -59 3 minecraft:air"
cmd "give $NAME minecraft:cherry_hanging_sign 1"
cmd "tp $NAME 0.5 -60 1.5 0 -10"
sleep 3
click_at $((WIN_W / 2)) $((WIN_H / 2)) 3
if wait_log "$W/client.out" 'sign editor wood=cherry hanging=true' 15; then ok "the hanging sign's board is cherry"; else bad "the hanging sign's board is cherry"; fi
xdotool type --delay 80 "Hang"
sleep 1
shot sign_hanging
key Escape
finish

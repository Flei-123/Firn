#!/usr/bin/env bash
# tools/mc/play/run_screen_gameblocks.sh -- command, structure and jigsaw block windows against the official 1.20.1 server: right click,
# type, confirm; the server's block data is the check. SCREEN_NEG=1 leaves out the typing, the gate has to FAIL.
set -uo pipefail
GATE=mc-screen-gameblocks
. "$(dirname "$0")/screen_env.sh"
SPOT="0 -59 3"

# right click until the client reports the window (the placed block may not have reached it yet)
open_window() {
    local i
    for i in $(seq 1 15); do
        click_at $((WIN_W / 2)) $((WIN_H / 2)) 3
        wait_log "$W/client.out" "$1" 3 && { sleep 1; return 0; }
    done
    bad "window did not open: $1"
}
put_block() { cmd "setblock $SPOT minecraft:air"; cmd "setblock $SPOT $1"; }
# type_text TEXT FIELD: type TEXT and wait until the client's field reads FIELD
type_text() {
    [ "${SCREEN_NEG:-0}" = 1 ] && return
    xdotool type --delay 80 "$1"
    wait_log "$W/client.out" "mcplay: field text=$2\$" 30 || bad "the field does not read $2"
}
# done_button LINE: click Done and wait until the client reports LINE, its packet
done_button() {
    click_at 270 $((WIN_H - 36)) 1
    wait_log "$W/client.out" "$1" 30 || bad "Done did not send: $1"
    sleep 1
}

start_server
export MCPLAY_DEBUG=1
SCREEN_CREATIVE=1 start_client
cmd "op $NAME"
cmd "gamemode creative $NAME"
cmd "tp $NAME 0.5 -60 0.5 0 0"
# capture the mouse while there is nothing to break (a creative left click destroys the block at once)
click_at $((WIN_W / 2)) $((WIN_H / 2)) 1
put_block minecraft:command_block
open_window 'command block window open'
type_text "say gate" "say gate"
click_at 630 320 1 # "Needs Redstone" -> "Always Active"
sleep 1 # the new label is drawn with the next picture
shot command
done_button 'mcplay: command block sent'
server_data "the command is stored" "data get block $SPOT Command" 'say gate'
server_data "always active is stored" "data get block $SPOT auto" ': 1b'

put_block 'minecraft:structure_block[mode=save]{mode:"SAVE",integrity:0.25f}'
open_window 'operator block window 11 open'
type_text "gate:hut" "gate:hut"
shot structure
done_button 'mcplay: structure block sent'
server_data "the structure name is stored" "data get block $SPOT name" 'gate:hut'
server_data "Done keeps the integrity the window was opened with" "data get block $SPOT integrity" ': 0.25f'

put_block minecraft:jigsaw
open_window 'operator block window 12 open'
type_text "x" "minecraft:emptyx"
shot jigsaw
done_button 'mcplay: jigsaw block sent'
server_data "the jigsaw name is stored" "data get block $SPOT name" 'minecraft:emptyx'
finish

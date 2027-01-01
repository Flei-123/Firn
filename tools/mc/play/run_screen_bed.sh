#!/usr/bin/env bash
# tools/mc/play/run_screen_bed.sh -- the bed window against the official 1.20.1 server: lie down, press "Leave Bed"; the server's
# sleeping position of the player is the check. SCREEN_NEG=1 leaves out the button, the gate has to FAIL.
set -uo pipefail
GATE=mc-screen-bed
. "$(dirname "$0")/screen_env.sh"
said() { if wait_log "$W/client.out" "$2" 30; then ok "$1"; else bad "$1"; fi; }
start_server
start_client
cmd "gamerule playersSleepingPercentage 101" # the night must not be slept away while the gate looks
cmd "time set night"
cmd "tp $NAME 0.5 -60 0.5 0 45"
cmd "setblock 0 -60 2 minecraft:red_bed[part=foot,facing=south]"
cmd "setblock 0 -60 3 minecraft:red_bed[part=head,facing=south]"
click_at $((WIN_W / 2)) $((WIN_H / 2)) 1 # capture the mouse
for i in $(seq 1 15); do
    click_at $((WIN_W / 2)) $((WIN_H / 2)) 3
    wait_log "$W/client.out" 'mcplay: bed screen open' 3 && break
done
said "lying down opens the window" 'mcplay: bed screen open'
server_data "the server sees the player asleep" "data get entity $NAME SleepingX" 'entity data: 0'
sleep 1
shot bed
[ "${SCREEN_NEG:-0}" = 1 ] || click_at $((WIN_W / 2)) $((WIN_H - 30 * GUI_S))
sleep 2
server_data "Leave Bed wakes the player" "data get entity $NAME SleepingX" 'Found no elements'
finish

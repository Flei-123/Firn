#!/usr/bin/env bash
# tools/mc/play/run_screen_credits.sh -- leaving the End through the exit portal against the official 1.20.1 server: the credits
# show, closing them brings the player back to the overworld (server data). Prints `RESULT mc-screen-credits`.
set -uo pipefail
GATE=mc-screen-credits
. "$(dirname "$0")/screen_env.sh"
said() { if wait_log "$W/client.out" "$2" 60; then ok "$1"; else bad "$1"; fi; }
start_server
start_client
click_at $((WIN_W / 2)) $((WIN_H / 2)) 1
# the End has no ground at the spot: keep the player from falling until there is a floor
cmd "effect give $NAME minecraft:slow_falling 60"
cmd "execute in minecraft:the_end run tp $NAME 0.5 100 0.5"
cmd "execute in minecraft:the_end run fill -2 99 -2 2 99 2 minecraft:obsidian"
sleep 6
# an exit portal block at the feet is what the dragon fight leaves behind
cmd "execute in minecraft:the_end run setblock 0 100 0 minecraft:end_portal"
said "the exit portal opens the credits" "mcplay: credits screen"
sleep 8
shot credits
if [ "${SCREEN_NEG:-0}" != 1 ]; then key Escape; fi
said "closing them asks the server to respawn" "mcplay: credits closed, respawn requested"
sleep 6
server_data "the player is back in the overworld" "data get entity $NAME Dimension" '"minecraft:overworld"'
finish

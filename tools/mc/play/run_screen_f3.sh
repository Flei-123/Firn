#!/usr/bin/env bash
# tools/mc/play/run_screen_f3.sh -- F3 combinations against the official 1.20.1 server; the server's playerGameType is the check
# for F3+N and F3+F4. Prints `RESULT mc-screen-f3`.
set -uo pipefail
GATE=mc-screen-f3
. "$(dirname "$0")/screen_env.sh"
said() { if wait_log "$W/client.out" "$2" 20; then ok "$1"; else bad "$1"; fi; }
# combo KEY: press KEY while F3 is held
combo() { xdotool keydown F3; sleep 0.4; xdotool key "$1"; sleep 0.6; xdotool keyup F3; sleep 0.6; }
start_server
start_client
cmd "op $NAME"
click_at $((WIN_W / 2)) $((WIN_H / 2)) 1
# the first combination must not race the world coming up
sleep 5
if [ "${SCREEN_NEG:-0}" != 1 ]; then
    combo q
    said "F3+Q lists the combinations" "mcplay: f3 message F3 + D = Clear chat"
    sleep 1; shot help
    combo d
    said "F3+D empties the chat" "mcplay: f3 chat cleared lines=0"
    combo n
fi
server_data "F3+N switches to spectator" "data get entity $NAME playerGameType" '3$'
if [ "${SCREEN_NEG:-0}" != 1 ]; then
    combo n
fi
server_data "F3+N switches back" "data get entity $NAME playerGameType" '0$'
if [ "${SCREEN_NEG:-0}" != 1 ]; then
    xdotool keydown F3; sleep 0.4; xdotool key F4; sleep 0.6; xdotool key F4; sleep 0.6; shot switcher; xdotool keyup F3; sleep 0.8
fi
# the first F4 opens on the current mode, the second press moves one on
server_data "F3+F4 picks the next mode" "data get entity $NAME playerGameType" '1$'
finish

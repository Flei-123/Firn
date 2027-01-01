#!/usr/bin/env bash
# tools/mc/play/run_screen_sign_chunk.sh -- block entity data from the chunk packet: a sign with text exists before the client
# joins, the editor must prefill it; the server's block data is the check. SCREEN_NEG=1 places the sign without text and must
# FAIL. Prints `RESULT mc-screen-sign-chunk`.
set -uo pipefail
GATE=mc-screen-sign-chunk
. "$(dirname "$0")/screen_env.sh"
start_server
TEXT='{front_text:{messages:['\''"Chunk"'\'','\''""'\'','\''""'\'','\''""'\'']}}'
[ "${SCREEN_NEG:-0}" = 1 ] && TEXT=''
cmd "setblock 2 -60 3 minecraft:oak_sign[rotation=8]$TEXT"
start_client
cmd "tp $NAME 2.5 -60 1.3 0 30"
sleep 3
use_target
wait_log "$W/client.out" 'sign editor open known=true' 15 || bad "editor did not open with the sign data"
sleep 2
xdotool type --delay 80 "!"
shot sign_chunk
key Escape
server_data "chunk data text prefilled" "data get block 2 -60 3 front_text.messages[0]" 'Chunk!'
finish

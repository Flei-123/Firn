#!/usr/bin/env bash
# tools/mc/play/run_screen_advancements.sh -- advancement and recipe toasts and the advancements window against the official 1.20.1
# server; the server grants, the client's log lines and screenshots are the check. Prints `RESULT mc-screen-advancements`.
set -uo pipefail
GATE=mc-screen-advancements
. "$(dirname "$0")/screen_env.sh"
# said LABEL PATTERN: the client printed PATTERN
said() { if wait_log "$W/client.out" "$2" 30; then ok "$1"; else bad "$1"; fi; }
start_server
start_client
click_at $((WIN_W / 2)) $((WIN_H / 2)) 1
said "the advancement list arrived" "mcplay: advancements ok=true"
if [ "${SCREEN_NEG:-0}" != 1 ]; then
    cmd "advancement grant $NAME only minecraft:story/root"
    cmd "advancement grant $NAME only minecraft:story/mine_stone"
    cmd "recipe give $NAME minecraft:stone_pickaxe"
fi
said "a completion is announced with its title" "mcplay: advancement toast Stone Age"
sleep 1
shot toasts
sleep 6
key l
said "the key opens the window with the story tab" "mcplay: advancements screen tabs=1"
sleep 2
shot window
# tooltip over the root node (window GUI pixel 22,64 of the centred 252x140 window)
xdotool mousemove --window "$WIN" $(( (WIN_W - 252 * GUI_S) / 2 + 22 * GUI_S )) $(( (WIN_H - 140 * GUI_S) / 2 + 64 * GUI_S ))
sleep 2
shot tooltip
key l
sleep 1
shot closed
finish

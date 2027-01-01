#!/usr/bin/env bash
# tools/mc/play/run_screen_stats.sh -- the statistics window, opened from the pause menu, against the official 1.20.1 server:
# the deaths it shows are the ones the server counted. Prints `RESULT mc-screen-stats`.
set -uo pipefail
GATE=mc-screen-stats
. "$(dirname "$0")/screen_env.sh"
said() { if wait_log "$W/client.out" "$2" 30; then ok "$1"; else bad "$1"; fi; }
start_server
start_client
click_at $((WIN_W / 2)) $((WIN_H / 2)) 1
# die twice, each time leaving the death screen by its Respawn button
for _ in 1 2; do
    cmd "kill $NAME"; sleep 3
    click_at $((WIN_W / 2)) 283; sleep 8 # the server shields a fresh respawn
done
# one thing for each further tab: a dropped block, a dropped item, a killed mob
for thing in dirt stick; do
    cmd "clear $NAME"; cmd "give $NAME minecraft:$thing 1"; sleep 1; key q
done
cmd "summon minecraft:iron_golem 6 -60 6"; sleep 1
cmd "damage @e[type=iron_golem,limit=1] 1000 minecraft:player_attack by $NAME"
key Escape
sleep 1
shot pause
# the Statistics button of the pause menu: GUI units of the window, y0 = (height - 166) / 4
UW=$((WIN_W / GUI_S)); UH=$((WIN_H / GUI_S))
if [ "${SCREEN_NEG:-0}" != 1 ]; then
    click_at $(( (UW / 2 + 53) * GUI_S )) $(( ((UH - 166) / 4 + 84) * GUI_S ))
fi
said "the button opens the window" "mcplay: statistics screen"
said "the server's death count arrives" "mcplay: statistics entries=[0-9]* deaths=2 "
sleep 1
shot statistics
# the tab buttons: 70 GUI units wide, 72 apart, 22 above the bottom edge
tab() { click_at $(( WIN_W / 2 + (($1 - 2) * 72 + 35) * GUI_S )) $((WIN_H - 12 * GUI_S)); said "$2 tab lists what was counted" "mcplay: statistics tab=$1 rows=1"; sleep 1; shot "statistics_$2"; }
tab 1 blocks
tab 2 items
tab 3 mobs
finish

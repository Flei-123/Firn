#!/usr/bin/env bash
# tools/mc/play/run_screen_teams.sh -- a team's colour and prefix decorate the member's name in the sidebar and the tab list
# (official 1.20.1 server; the pixels of the chat colour red are the check). Prints `RESULT mc-screen-teams`.
set -uo pipefail
GATE=mc-screen-teams
. "$(dirname "$0")/screen_env.sh"
# red_in LABEL SHOT X0 Y0 X1 Y1
red_in() {
    local n; n=$(python3 -I tools/mc/play/red_text.py "$W/$2.png" "$3" "$4" "$5" "$6")
    if [ "${n:-0}" -ge 40 ]; then ok "$1 ($n red pixels)"; else bad "$1 (${n:-0} red pixels)"; fi
}
start_server
start_client
click_at $((WIN_W / 2)) $((WIN_H / 2)) 1
cmd 'team add red'
cmd 'team modify red color red'
cmd 'team modify red prefix {"text":"[R] "}'
cmd 'scoreboard objectives add kills dummy'
cmd 'scoreboard objectives setdisplay sidebar kills'
cmd "scoreboard players set $NAME kills 7"
[ "${SCREEN_NEG:-0}" = 1 ] || cmd "team join red $NAME"
sleep 3
shot sidebar
xdotool keydown Tab
sleep 2
shot tablist
xdotool keyup Tab
# the score numbers are red by themselves: the box ends left of the number column
red_in "the sidebar name is red" sidebar $((WIN_W - 200)) 150 $((WIN_W - 24)) 380
red_in "the tab list name is red" tablist 200 0 $((WIN_W - 200)) 100
finish

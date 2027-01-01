#!/usr/bin/env bash
# tools/mc/play/run_screen_recipes.sh -- recipe book against the official 1.20.1 server: all recipes unlocked, the book opened in the
# crafting table, searched, filtered and a recipe placed by click; the player's inventory on the server is the check.
# Prints `RESULT mc-screen-recipes`.
set -uo pipefail
GATE=mc-screen-recipes
. "$(dirname "$0")/screen_env.sh"
PW=176; PH=166
# GUI coordinates on the whole window: the book sits left of the panel, which moves 77 px aside
screen_click() { click_at $(( $1 * GUI_S )) $(( $2 * GUI_S )); }
panel_click() { gui_click $PW $PH $(( $1 + ${SHIFT:-0} )) $2; }
# the newest recipe book line of the client must match
book_says() { local i; for i in $(seq 1 100); do grep 'mcplay: recipe book=' "$W/client.out" | tail -1 | grep -cE -- "$2" >/dev/null && { ok "$1"; return; }; sleep 0.2; done; bad "$1 (client said: $(grep 'mcplay: recipe book' "$W/client.out" | tail -1))"; }
start_server
start_client
cmd "setblock 0 -60 2 minecraft:crafting_table"
cmd "clear $NAME"
cmd "give $NAME minecraft:oak_planks 2"
cmd "recipe give $NAME *"
cmd "tp $NAME 0.5 -60 0.5 0 35"
sleep 2
use_target
sleep 3
panel_click 15 39                 # the book button of the crafting table
SHIFT=77
book_says "book opens with every recipe" 'tab=0 buttons=[0-9]{3} filter=false'
shot book
BX=$(( (WIN_W / GUI_S - 147) / 2 - 86 )); BY=$(( (WIN_H / GUI_S - 166) / 2 ))
screen_click $(( BX + 40 )) $(( BY + 19 ))   # search field
xdotool type --delay 150 "stick"
book_says "search narrows the list (and typing e keeps the panel)" 'buttons=[1-9] filter'
shot search
screen_click $(( BX + 123 )) $(( BY + 20 ))  # craftable only
book_says "filter shows what two planks make" 'buttons=1 filter=true'
sleep 2
shot filtered
if [ "${SCREEN_NEG:-0}" != 1 ]; then screen_click $(( BX + 23 )) $(( BY + 43 )); fi   # first recipe button
sleep 4
shot placed
panel_click 132 43                # take the sticks
sleep 1
panel_click 16 150                # into hotbar slot 1
sleep 3
server_data "the placed recipe was crafted" "data get entity $NAME Inventory" 'minecraft:stick'
finish

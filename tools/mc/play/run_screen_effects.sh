#!/usr/bin/env bash
# tools/mc/play/run_screen_effects.sh -- status effect icons and the shulker box window against the official 1.20.1 server; the
# screenshots are checked by pixel difference, the shulker item by the server's data. Prints `RESULT mc-screen-effects`.
set -uo pipefail
GATE=mc-screen-effects
. "$(dirname "$0")/screen_env.sh"
# corner_changed LABEL A B: the top right 100x60 pixels of two screenshots differ
corner_changed() {
    if python3 -I -c 'import sys; from PIL import Image, ImageChops; a,b=[Image.open(p).convert("RGB").crop((754,0,854,60)) for p in sys.argv[1:]]; sys.exit(0 if sum(1 for p in ImageChops.difference(a,b).getdata() if sum(p)>60)>400 else 1)' "$W/$2.png" "$W/$3.png"; then ok "$1"; else bad "$1"; fi
}
start_server
start_client
click_at $((WIN_W / 2)) $((WIN_H / 2)) 1
cmd "tp $NAME 0.5 -60 0.5 0 -30"
sleep 6
shot plain
if [ "${SCREEN_NEG:-0}" != 1 ]; then
    cmd "effect give $NAME minecraft:speed 600 0"
    cmd "effect give $NAME minecraft:poison 600 0"
fi
sleep 3
shot effects
corner_changed "effect icons appear in the top right corner" plain effects

cmd "clear $NAME"
cmd "setblock 0 -60 2 minecraft:shulker_box[facing=up]{Items:[{Slot:4b,id:\"minecraft:diamond\",Count:3b}]}"
cmd "tp $NAME 0.5 -60 0.5 0 35"
sleep 3
click_at $((WIN_W / 2)) $((WIN_H / 2)) 3
sleep 4
shot shulker
# fifth slot of the first row, shift click moves the diamonds to the player
xdotool keydown shift
gui_click 176 166 $((8 + 4 * 18 + 8)) $((18 + 8))
xdotool keyup shift
sleep 3
server_data "the shulker window hands its item to the player" "data get entity $NAME Inventory" 'minecraft:diamond'
finish

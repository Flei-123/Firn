#!/usr/bin/env bash
# tools/mc/play/run_self_pose.sh [off|gl|vk] -- the own figure in third person on the official 1.20.1 server: elytra on
# the back, lying in a bed after using it, spinning with a riptide trident. `off` does none of it and must fail.
# Prints `RESULT mc-play-self-pose: ok|FAIL`.
set -uo pipefail
GATE=mc-play-self-pose
MODE=${1:-on}
. "$(dirname "$0")/world_env.sh"
[ "$MODE" = gl ] && export MCPLAY_GL=1
[ "$MODE" = vk ] && export MCPLAY_GFX=vk
export MCPLAY_CAM3P=1

act() { [ "$MODE" = off ] || "$@"; }
said() { wait_for "mcplay: player pose own $1" 6 || bad "own $1 was not drawn"; }
use_click() { xdotool mousedown 3; sleep "$1"; xdotool mouseup 3; }
# pixels that differ clearly between two screenshots
changed() { python3 -I -c '
import sys
from PIL import Image, ImageChops
a, b = (Image.open(p).convert("RGB") for p in sys.argv[1:3])
print(sum(1 for p in ImageChops.difference(a, b).getdata() if max(p) > 40))' "$W/$1.png" "$W/$2.png"; }

world_up
client_up 120
wid=$(xdotool search --name mcplay 2>/dev/null | head -1)
[ -n "$wid" ] && xdotool windowfocus "$wid" mousemove --window "$wid" 320 180 2>/dev/null
cmd "gamemode survival WorldA"
sleep 2
shot bare
act cmd "item replace entity WorldA armor.chest with minecraft:elytra"
sleep 2
shot winged
said elytra
n=$(changed bare winged)
echo "  elytra changed $n pixels"
[ "$n" -gt 200 ] || bad "no wings on the screen ($n pixels)"
cmd "item replace entity WorldA armor.chest with minecraft:air"

# walls keep the water from flowing out and carrying the player away from the bed later
cmd "fill -4 -60 1 4 -58 7 minecraft:glass"
cmd "fill -3 -60 2 3 -58 6 minecraft:water"
cmd 'item replace entity WorldA weapon.mainhand with minecraft:trident{Enchantments:[{id:"minecraft:riptide",lvl:3s}]}'
cmd "tp WorldA 0.5 -60 3.5 0 0"
sleep 3
act use_click 1.2
said riptide
shot spinning
sleep 2
cmd "fill -4 -60 1 4 -58 7 minecraft:air"
cmd "item replace entity WorldA weapon.mainhand with minecraft:air"

cmd "time set 13000"
cmd "setblock 0 -60 2 minecraft:red_bed[facing=south,part=foot]"
cmd "setblock 0 -60 3 minecraft:red_bed[facing=south,part=head]"
cmd "tp WorldA 0.5 -60 0.5 0 35"
sleep 4
act use_click 0.2
said sleeping
sleep 2
shot sleeping
finish
